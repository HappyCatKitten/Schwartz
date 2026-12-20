        // Data-only instructions. Only graphs with member state or control flow
        // include this interpreter. Delay uses elapsed simulation time.
        flow=(()=>{
            // Engine time (14) stops on pause. Course time (53) also
            // freezes at the goal, even if the rest of the world keeps ticking.
            const initial=scene.gameplay_variables??[];
            const members=new Map(), pending=new Map();
            // Watch the running graph without exposing a global debugging API.
            function watch(){
                if(!initial.length||new URLSearchParams(location.search).get("variables")!=="1")
                    return null;
                const view=document.createElement("aside");
                view.id="blueprint-watch";
                view.setAttribute("aria-label","Level Blueprint variables");
                view.style.cssText="position:fixed;left:max(50%,min(183px,65vw));transform:translateX(-50%);top:3vh;width:min(176px,52vw);max-height:56vh;overflow:auto;background:#0a101def;border:1px solid #86ceff40;border-radius:12px;padding:10px 12px;box-shadow:0 10px 24px #0003;font:12px/1.5 system-ui";
                const add=(parent,tag,text,style)=>{
                    const el=document.createElement(tag);
                    el.textContent=text;
                    el.style.cssText=style;
                    parent.append(el);
                    return el;
                };
                const scoped=initial.some(v=>v.owner);
                add(view,"div",scoped?"Blueprint variables":"Level Blueprint","font-weight:650;font-size:13px");
                const phase=add(view,"div","","color:#a7bfd2;font-size:11px;margin:0 0 8px");
                const list=add(view,"dl","","margin:0");
                let previous;
                const rows=initial.map(({name,owner})=>{
                    if(scoped&&(!list.childElementCount||owner!==previous)){
                        add(list,"div",owner??"Level","color:#a7bfd2;overflow-wrap:anywhere;font-size:11px;padding-top:5px");
                        previous=owner;
                    }
                    const row=add(list,"div","","display:flex;align-items:baseline;gap:6px;flex-wrap:wrap;border-top:1px solid #789abe33;padding:6px 0;overflow-wrap:anywhere");
                    add(row,"dt",owner?name.slice(owner.length+1):name,"color:#c6d6e3");
                    return add(row,"dd","","margin:0 0 0 auto;font:600 13px ui-monospace,monospace;text-align:right");
                });
                if(codes.size===1){
                    const [code]=codes;
                    const trigger=add(view,"button","Press "+code.replace(/^(Key|Digit)/,""),
                        "width:100%;margin-top:5px;padding:7px;background:#77e3ff;color:#081526");
                    trigger.onclick=()=>{
                        trigger.blur();
                        dispatch("key_pressed",code);
                        dispatch("key_released",code);
                    };
                }
                document.body.append(view);
                view.hidden=true;
                // Keep both the watched scene and its values in frame on a phone.
                const adapt=()=>{
                    const ratio=Math.max(1,1.43*innerHeight/innerWidth);
                    engine.fov=Math.min(110,Math.atan(Math.tan(scene.camera[5]*Math.PI/360)*ratio)*360/Math.PI);
                };
                window.addEventListener("resize",adapt);
                adapt();
                return active=>{
                    if(active!==undefined)view.hidden=!active;
                    phase.textContent=pending.size?"Waiting · "+pending.size+" pending":"Live · "+state.actionsFired+" actions";
                    rows.forEach((cell,i)=>{
                        const v=members.get(initial[i].name), text=String(v);
                        if(cell.textContent===text)return;
                        cell.textContent=text;
                        cell.style.color=v===false?"#ffaed3":"#7eeaff";
                    });
                };
            }
            const refresh=watch();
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
                refresh,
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
                    if(ready.length)refresh?.();
                },
                state(){
                    const out={pendingDelays:pending.size};
                    for(const [key,value] of members)out["variable."+key]=value;
                    return out;
                }
            };
        })();
