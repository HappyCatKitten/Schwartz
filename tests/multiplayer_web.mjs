// Run from a same-origin site that serves the headless multiplayer SDK.
// Worker ports substitute for transport. The server and both clients have
// independent heaps. No network service is needed to exercise the protocol.
export async function testMultiplayer(sdkUrl) {
    const url=new URL(sdkUrl,location.href);
    const {MatchServer}=await import(url.href);
    const server=await MatchServer.create();
    const code=`
        import {MatchClient} from ${JSON.stringify(url.href)};
        let client;
        self.onmessage=async({data})=>{
            try{
                if(data.welcome){
                    client=await MatchClient.connect(data.welcome);
                    postMessage({owner:client.owner});
                }else if(data.stop){
                    client.reconcile(data.stop);
                    postMessage({local:client.local(),state:client.state()});
                }else{
                    const {snapshot,turn,side}=data;
                    if(snapshot)client.reconcile(snapshot);
                    const packet=client.predict(turn<90?side:0,0,turn===27);
                    postMessage({packet,local:client.local()},[packet.buffer]);
                }
            }catch(e){postMessage({failure:String(e)})}
        };
    `;
    const src=URL.createObjectURL(new Blob([code],{type:"text/javascript"}));
    const users=[-1,1].map(side=>({side,worker:new Worker(src,{type:"module"}),...server.join([side,0,0])}));
    function send(user,msg){
        return new Promise((ok,fail)=>{
            user.worker.onmessage=({data})=>data.failure?fail(new Error(data.failure)):ok(data);
            user.worker.onerror=e=>fail(new Error(e.message));
            user.worker.postMessage(msg);
        });
    }
    try{
        for(const user of users){
            const r=await send(user,{welcome:user.packet});
            if(r.owner!==user.owner) throw new Error("Wrong recipient");
        }
        let maxPacket=0, lost=0, held=null, maxHeight=0;
        for(let turn=0;turn<180;turn++){
            const snapshot=server.snapshotDue?server.snapshot():null;
            const inputs=await Promise.all(users.map(user=>send(user,{snapshot,turn,side:user.side})));
            if(held){
                server.receive(held.owner,held.packet);
                held=null;
            }
            for(const [i,{packet,local}] of inputs.entries()){
                maxPacket=Math.max(maxPacket,packet.length,snapshot?.length??0);
                maxHeight=Math.max(maxHeight,local.predicted[1]);
                if(turn%10===3){lost++;continue;}
                const {owner}=users[i];
                if(i===1&&turn%4===0)held={owner,packet};
                else if(!server.receive(owner,packet))throw new Error("Packet rejection");
            }
            if(server.step().length)throw new Error("Unexpected disconnection");
        }
        const stop=server.snapshot();
        const results=await Promise.all(users.map(user=>send(user,{stop})));
        const state=server.state();
        for(const [i,{local,state:observed}] of results.entries()){
            if(JSON.stringify(observed)!==JSON.stringify(state)||
               JSON.stringify(local.predicted)!==JSON.stringify(state.players[i].position))
                throw new Error("Worker state did not converge");
        }
        if(maxHeight<1 || state.players[0].position[0]>-9 || state.players[1].position[0]<9)
            throw new Error("Player did not jump or move");
        return {ticks:state.tick,positions:state.players.map(p=>p.position),maxHeight,maxPacket,lost};
    }finally{
        users.forEach(user=>user.worker.terminate());
        URL.revokeObjectURL(src);
        server.dispose();
    }
}
