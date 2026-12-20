    // Only linked into levels with converted Blueprint rules.
    gameplay=(()=>{
        const bindings=new Map(), codes=new Set(), consumed=new Set(), components=new Set();
        let overlaps=false, timer, state;
        for(const rule of scene.gameplay){
            if(rule.code){
                codes.add(rule.code);
                if(rule.consume_input!==false)consumed.add(rule.code);
            }
            if(rule.trigger)overlaps=true;
            const subject=rule.code??rule.trigger??"";
            if(rule.component)components.add(subject);
            const key=(rule.component?"component/":"")+rule.event+"/"+subject;
            if(!bindings.has(key))bindings.set(key,[]);
            bindings.get(key).push(rule.actions);
        }
        const groupOf=new Map(), touching=new Map();
        for(const group of scene.chaos?.channels?.actor_groups??[])
            for(const component of group)groupOf.set(component,group[0]);
        // A shared key can run several actors' graphs. The first instruction
        // is often an internal counter update, not a description of the key.
        const actorKeys=scene.gameplay.some(rule=>rule.owner&&rule.code);
        const hints=new Map();
        for(const rule of scene.gameplay){
            if(!rule.code||hints.has(rule.code)&&rule.event==="key_released")continue;
            const key=rule.code.replace(/^(Key|Digit)/,""), first=rule.actions[0];
            if(actorKeys){hints.set(rule.code,key);continue}
            const action={fire_impulse:"pulse",add_impulse:"impulse",print_string:"message",
                set_simulate_physics:first.simulate?"simulate":"freeze",open_level:"travel",
                set_variable:"set "+first.name,branch:"branch",sequence:"sequence",delay:"delay"}[first.kind];
            hints.set(rule.code,key+" "+action);
        }
        const shortcuts=[...hints.values()];
        if(actorKeys)shortcuts.sort();
        const messages=[];
        const notice=document.createElement("output");
        notice.setAttribute("aria-live","polite");
        notice.style.cssText="position:fixed;top:3vh;left:3vw;padding:9px 16px;max-width:90vw;overflow-wrap:anywhere;white-space:pre-wrap;background:#101421eb;color:#adf1ff;border-left:3px solid #61d9fa;border-radius:4px;pointer-events:none";
        notice.hidden=true;
        document.body.append(notice);
        function show(text){
            clearTimeout(timer);
            if(notice.hidden)messages.length=0;
            messages.push(text);
            if(messages.length>4)messages.shift();
            notice.textContent=messages.join("\n");
            notice.hidden=false;
            timer=setTimeout(()=>{notice.hidden=true},3500);
        }
        function dispatch(event,subject=""){
            const chains=bindings.get(event+"/"+subject);
            if(!chains)return;
            for(const chain of chains){
                state.rulesFired++;
                run(chain);
            }
            flow?.refresh?.();
        }
        let flow=null;
        /*%FLOW%*/
        function run(chain){
            for(const action of chain){
                state.actionsFired++;
                switch(action.kind){
                    case "print_string":
                        state.lastMessage=action.text;
                        show(action.text);
                        break;
                    case "set_simulate_physics":
                        if(engine.chaos.body(action.target).enabled)
                            engine.chaos.setSimulating(action.target,action.simulate);
                        break;
                    case "add_impulse":{
                        const body=engine.chaos.body(action.target);
                        if(body.enabled&&body.simulating)
                            engine.chaos.impulse(action.target,action.impulse);
                        break;
                    }
                    case "fire_impulse":
                        engine.chaos.fireField(action.target);
                        break;
                    case "open_level":
                        state.nextLevel=action.level;
                        if(agentMode)break;
                        if(parent===window)show("Open the project launcher to travel to "+action.level);
                        else parent.postMessage({type:"schwartz:open-level",level:action.level},"*");
                        break;
                    default:
                        try{flow.action(action)}
                        catch(error){
                            if(!(error instanceof RangeError))throw error;
                            state.gameplayErrors++;
                            show(error.message);
                            return;
                        }
                }
            }
        }
        // Agent tests record the request without navigating the test runner.
        const agentMode=new URLSearchParams(location.search).has("agent");
        return {
            codes, consumed, overlaps,
            help:(actorKeys?"Game keys ":"")+shortcuts.slice(0,8).join(actorKeys?" / ":" · ")+(hints.size>8?" …":""),
            reset(active){
                clearTimeout(timer);
                touching.clear();
                flow?.reset();
                notice.hidden=true;
                notice.textContent="";
                state={rulesFired:0,actionsFired:0,lastMessage:"",nextLevel:"",gameplayErrors:0};
                if(active)dispatch("begin_play");
                flow?.refresh?.(active);
            },
            key(code,pressed){dispatch(pressed?"key_pressed":"key_released",code)},
            advance(){flow?.advance()},
            step(batch){
                if(batch.dropped)touching.clear();
                for(const edge of batch.events){
                    const begin=edge.type==="BeginOverlap", actor=groupOf.get(edge.body);
                    if(components.has(edge.trigger))
                        dispatch(begin?"component/begin_overlap":"component/end_overlap",edge.trigger);
                    if(actor){
                        const key=edge.trigger+"/"+actor, count=touching.get(key)??0;
                        if(begin)touching.set(key,count+1);
                        else if(count>1)touching.set(key,count-1);
                        else touching.delete(key);
                        if(begin?count>0:count>1)continue;
                    }
                    dispatch(begin?"begin_overlap":"end_overlap",edge.trigger);
                }
            },
            state:()=>({...state,...flow?.state()})
        };
    })();
