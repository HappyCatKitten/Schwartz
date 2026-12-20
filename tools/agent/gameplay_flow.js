        // Data-only instructions. Only graphs with member state or control flow
        // include this interpreter. Delay uses elapsed simulation time.
        flow=(()=>{
            // Engine time (14) stops on pause. Course time (53) also
            // freezes at the goal, even if the rest of the world keeps ticking.
            const initial=scene.gameplay_variables??[];
            const members=new Map(), pending=new Map();
            function read(expr){
                if(typeof expr!=="object")return expr;
                if(Object.hasOwn(expr,"get"))return members.get(expr.get);
                const values=expr.args.map(read), [a,b]=values;
                switch(expr.op){
                    case "not":return !a;
                    case "and":return values.every(Boolean);
                    case "or":return values.some(Boolean);
                    case "eq":return a===b;
                    case "ne":return a!==b;
                    case "lt":return a<b;
                    case "le":return a<=b;
                    case "gt":return a>b;
                    case "ge":return a>=b;
                }
                // Integer operations follow signed 32-bit arithmetic even when
                // the exact product exceeds JavaScript's safe integer range.
                const integer=expr.numeric==="int";
                return values.reduce((x,y)=>{
                    let r;
                    switch(expr.op){
                        case "add":r=x+y;break;
                        case "sub":r=x-y;break;
                        case "mul":r=integer?Math.imul(x,y):x*y;break;
                        default:throw Error("Invalid graph operator");
                    }
                    if(!Number.isFinite(r))throw RangeError("Non-finite Blueprint result");
                    return integer?r|0:r;
                });
            }
            return {
                reset(){
                    pending.clear();
                    members.clear();
                    for(const v of initial)members.set(v.name,v.value);
                },
                action(node){
                    switch(node.kind){
                        case "set_variable":
                            members.set(node.name,read(node.value));
                            break;
                        case "branch":
                            run(read(node.condition)?node.then:node.else);
                            break;
                        case "sequence":
                            // A latent child yields to the next sequence output.
                            for(const child of node.steps)run(child);
                            break;
                        case "delay":{
                            // The same UE node can appear under multiple events.
                            const key=node.id??node;
                            if(!pending.has(key))
                                pending.set(key,{node,due:engine.stats[14]+node.seconds});
                            break;
                        }
                        default:throw Error("Invalid graph instruction");
                    }
                },
                advance(){
                    if(!pending.size)return;
                    const now=engine.stats[14];
                    // Snapshot ready continuations. Even a zero delay scheduled
                    // by a continuation yields until a subsequent game update.
                    const ready=[];
                    for(const [key,item] of pending)if(now>=item.due)ready.push(key);
                    for(const key of ready){
                        const {node}=pending.get(key);
                        pending.delete(key);
                        run(node.then);
                    }
                },
                state(){
                    const out={pendingDelays:pending.size};
                    for(const [key,value] of members)out["variable."+key]=value;
                    return out;
                }
            };
        })();
