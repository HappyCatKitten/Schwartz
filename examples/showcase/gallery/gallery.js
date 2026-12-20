"use strict";
(() => {
    const $=id=>document.getElementById(id);
    const {sizes,offline,extras}=window.libraryData;
    const scenes=[
        {slug:"lower-sector",name:"Lower Sector",dir:"Lower Sector",artist:"Michael Altuna",
         credit:"https://michaelaltuna.com/lowersector",focus:60,mobile:62,
         description:"Explore a rain-soaked freight yard where neon signs and brake lights reflect off the asphalt."},
        {slug:"namaqualand",name:"Namaqualand",dir:"Namaqualand",artist:"Poly Haven",
         credit:"https://blog.polyhaven.com/namaqualand/",focus:54,mobile:54,
         description:"Fly over the Northern Cape at sunrise, then drop to ground level among the wildflowers."},
        {slug:"smugglers-cove",name:"Smuggler’s Cove",dir:"Smugglers Cove",artist:"Poly Haven",
         credit:"https://polyhaven.com/collections",focus:72,mobile:82,
         description:"Drift past tall ships and timber piers, then climb to a hilltop fort overlooking the bay."}
    ];
    const originals=[
        {slug:"neon-run",name:"Neon Run",dir:"Neon Run",artist:"Schwartz",
         credit:"https://github.com/HappyCatKitten/Schwartz/tree/main/examples/neon",focus:68,mobile:57,
         description:"Chase a custom coupe through a rain-soaked neon district, from the tread on the tyres to the monorail overhead."},
        {slug:"dyson-sphere",name:"Dyson Sphere",dir:"Dyson Sphere",artist:"Schwartz",
         credit:"https://github.com/HappyCatKitten/Schwartz/tree/main/examples/dyson",focus:54,mobile:71,
         description:"Rise over a moon’s storm clouds and fly through six illuminated rings. In the live scene, press Q to cycle through Ultra, High, Native and Fast."},
        {slug:"ocean-research",name:"Ocean Research",dir:"Ocean Research",artist:"Avery Lanier · Schwartz",
         credit:"https://github.com/N3onNarwhal/OceanResearch",focus:63,mobile:67,duration:"0:48",
         description:"Take the helm of RV Sable as a squall rolls in. Switch between six weather presets or watch the crossing from seven cameras."}
    ];
    for(const story of originals)
        if(window.libraryData.originals?.includes(story.slug))scenes.push({...story,single:true});
    $("cards").style.setProperty("--count",scenes.length);
    const hasFilm=s=>!window.libraryData.films||window.libraryData.films.includes(s.slug);
    const others=extras.map(([slug,name,description,bytes])=>({slug,name,description,bytes,extra:true}));
    const dualDemo=slug=>["lightwell","sundial","afterimage","dynamo"].includes(slug);
    const canSwitch=item=>item&&(item.mode==="run"||dualDemo(item.scene.slug));
    const two=i=>String(i).padStart(2,"0");
    const mb=bytes=>bytes>=1e6?Math.ceil(bytes/1e6)+" MB":Math.ceil(bytes/1e3)+" KB";
    const icon=(id,cls="")=>'<svg class="'+cls+'" aria-hidden="true"><use href="#'+id+'"/></svg>';
    const hash=()=>location.hash.slice(1).split("/");
    const writeHash=(path,replace=false)=>{
        if(path===location.hash.slice(1))return;
        try{history[replace?"replaceState":"pushState"](null,"","#"+path)}
        catch{location.hash=path}
    };
    let selected=0,quality="compact",active=null,previousFocus=null,serial=0;
    const renderer=$("renderer");
    const requested=new URLSearchParams(location.search).get("backend");
    renderer.value=["webgpu","webgl2"].includes(requested)?requested:"auto";
    renderer.options[1].disabled=!navigator.gpu;
    let angle="street",light="day",returnTo="";
    const physics=[];
    const dialogs=[$("pair"),$("library"),$("player"),$("upgrades"),$("physics")];
    const open=()=>dialogs.find(e=>e.open);
    const buttonFocus=()=>document.activeElement?.matches("button,a")?document.activeElement:null;
    const galleryURL=()=>scenes[selected].slug;
    function setQuality(q){
        quality=q==="full"?"full":"compact";
        const s=sizes[scenes[selected].slug];
        $("quality").hidden=!!s.single;
        $("single-size").hidden=!s.single;
        if(s.single){
            qualityMenu(false);
            $("single-size").textContent=(["dyson-sphere","ocean-research"].includes(scenes[selected].slug)?
                "WebGPU / WebGL 2 · ":"WebGL 2 · ")+mb(s.single);
            return;
        }
        $("quality-label").textContent=quality==="full"?"Full detail":"Compact";
        $("transfer").textContent=mb(s[quality]);
        document.querySelectorAll("[data-quality]").forEach(b=>{
            b.setAttribute("aria-pressed",b.dataset.quality===quality);
            b.querySelector(".size").textContent=mb(s[b.dataset.quality]);
        });
    }
    function qualityMenu(show){
        $("quality-list").hidden=!show;
        $("quality").setAttribute("aria-expanded",show);
    }
    $("quality").onclick=()=>qualityMenu($("quality-list").hidden);
    for(const b of document.querySelectorAll("[data-quality]"))b.onclick=()=>{
        setQuality(b.dataset.quality);qualityMenu(false);$("quality").focus();
    };
    document.addEventListener("pointerdown",e=>{if(!e.target.closest(".options"))qualityMenu(false)});
    document.addEventListener("focusin",e=>{if(!e.target.closest(".options"))qualityMenu(false)});
    // Keep the poster, thumbnail and film in sync across cached Pages releases.
    function artwork(slug,kind){
        const build=window.libraryData.builds?.[slug];
        return "media/"+slug+"-"+kind+".webp"+(build?"?v="+build:"");
    }
    const compareCut=document.createElement("a");
    compareCut.className="compare-cut";
    compareCut.textContent="Before & after ↗";
    compareCut.hidden=true;
    $("single-size").after(compareCut);
    const cards=scenes.map((s,i)=>{
        const el=document.createElement("button");
        el.className="card";
        el.setAttribute("aria-label","Select "+s.name);
        el.innerHTML='<img><span class="num">'+two(i+1)+'</span><b><small>Schwartz</small>'+s.name+'</b><span class="indicator">'+icon("check")+'</span>';
        el.firstElementChild.src=artwork(s.slug,"thumb");
        el.firstElementChild.alt=s.name+" rendered in Schwartz";
        el.onclick=()=>select(i,true);
        $("cards").append(el);
        return el;
    });
    function select(i,change=false){
        selected=(i+scenes.length)%scenes.length;
        const s=scenes[selected];
        if(change)writeHash(s.slug,true);
        const ticket=++serial;
        const hero=$("hero"),path=artwork(s.slug,"hero");
        if(hero.getAttribute("src")!==path){
            const next=new Image();
            next.alt=s.name+" rendered in Schwartz";
            next.style.opacity="0";
            next.style.setProperty("--focal",s.focus+"%");
            next.style.setProperty("--mobile",s.mobile+"%");
            next.onload=()=>{
                if(ticket!==serial)return;
                hero.removeAttribute("id");
                next.id="hero";hero.after(next);
                requestAnimationFrame(()=>requestAnimationFrame(()=>next.style.opacity="1"));
                setTimeout(()=>hero.remove(),590);
            };
            next.src=path;
        }
        $("title").textContent=s.name;
        $("title").classList.toggle("long",s.name.length>12);
        $("blurb").textContent=s.description;
        const compare=window.libraryData.comparisons?.[s.slug];
        compareCut.hidden=!compare;
        if(compare)compareCut.href=compare;
        $("watch").hidden=!hasFilm(s);
        $("watch").querySelector("span").textContent=s.duration||"0:32";
        $("source").href=s.credit;
        $("source").textContent=s.artist;
        $("index").textContent=two(selected+1)+" / "+two(scenes.length);
        for(let k=0;k<cards.length;k++)cards[k].setAttribute("aria-pressed",k===selected);
        revealCard();
        document.title=s.name+" · Schwartz Engine";
        setQuality(quality);
    }
    function revealCard(){
        const shelf=$("cards");
        if(shelf.scrollWidth>shelf.clientWidth){
            const rect=cards[selected].getBoundingClientRect();
            const area=shelf.getBoundingClientRect();
            if(rect.left<area.left||rect.right>area.right)
                shelf.scrollLeft+=rect.left-area.left+(rect.width-area.width)/2;
        }
    }
    window.addEventListener("resize",revealCard);
    $("forward").onclick=()=>select(selected+1,true);
    $("backward").onclick=()=>select(selected-1,true);
    const livePath=(s,q,options)=>{
        const base=offline?s.dir+"/"+s.dir+(!s.single&&q==="compact"?" Compact":"")+".html":
            s.single?"extras/"+s.slug+".html":"scenes/"+s.slug+"/index.html";
        const query=new URLSearchParams(s.single ? options : {quality:q,...options});
        if(renderer.value!=="auto")query.set("backend",renderer.value);
        const build=window.libraryData.builds?.[s.slug];
        if(build)query.set("v",build);
        return query.size?base+"?"+query:base;
    };
    const moviePath=s=>{
        const v=window.libraryData.filmVersions?.[s.slug];
        return offline?s.dir+"/"+s.dir+".mp4":"films/"+s.slug+".mp4"+(v?"?v="+v:"");
    };
    function stop(){
        const current=active;
        active=null;
        if(!current)return;
        const {el}=current;
        clearTimeout(current.startup);
        clearTimeout(current.switchTimer);
        if(el.tagName==="VIDEO"){
            el.pause();el.removeAttribute("src");el.load();
        }else{
            // The embedded engine has its own audio graph and WebGL objects.
            // Close them before the browser recycles this browsing context.
            try{
                el.contentWindow.postMessage({type:"schwartz:dispose"},offline?"*":location.origin);
                el.contentWindow.film?.dispose?.();
            }catch{}
        }
        el.remove();
        $("screen").replaceChildren();
    }
    function showDialog(box){
        qualityMenu(false);
        if(!open())previousFocus=buttonFocus();
        for(const d of dialogs)if(d!==box&&d.open)d.close();
        if(!box.open)box.showModal();
    }
    function hideDialogs(){
        stop();
        for(const d of dialogs)if(d.open)d.close();
        if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});
    }
    function back(){
        if(active&&returnTo){
            const path=returnTo;
            returnTo="";
            writeHash(path,true);
            route();
        }else{
            hideDialogs();writeHash(galleryURL(),true);
            document.title=scenes[selected].name+" · Schwartz Engine";
            if(previousFocus?.isConnected)previousFocus.focus({preventScroll:true});
        }
    }
    for(const d of dialogs)d.oncancel=e=>{e.preventDefault();back()};
    for(const b of document.querySelectorAll("[data-back]"))b.onclick=back;
    $("return").onclick=back;
    function problem(message){
        if(!active)return;
        clearTimeout(active.startup);
        $("problem").hidden=false;
        $("reason").textContent=message;
        $("fallback").hidden=active.scene.extra||!hasFilm(active.scene);
        $("fallback").textContent=active.mode==="watch"?"Run scene":"Watch film";
        $("retry").textContent=quality==="full"&&active.mode==="run"&&!active.scene.single?"Try compact":"Try again";
    }
    function launch(scene,mode,options={},replace=false,update=true){
        if(mode==="watch"&&!hasFilm(scene))mode="run";
        const {name,slug,extra}=scene;
        stop();showDialog($("player"));
        const isFilm=mode==="watch";
        if(update){
            let suffix="";
            if(slug==="ocean-research"&&options.weather)suffix+="/"+options.weather;
            else if(options.camera)suffix+="/"+options.camera+"/"+options.light;
            if(options.lighting)suffix+="/"+options.lighting;
            if(options.ao)suffix+="/contact/"+options.ao+(options.aoView?"/mask":"");
            if(slug==="lower-sector"&&options.bounces){
                suffix+=(options.adaptive?"/combined/":options.links?"/links/":"/bounces/")+options.bounces;
            }else if(options.adaptive)suffix+="/adaptive";
            else if(options.rays)suffix+="/"+options.rays;
            else if(options.graph)suffix+="/graph";
            if(options.geometry){
                suffix+="/"+options.geometry;
                if(options.look)suffix+="/"+options.look;
                if(options.shot)suffix+="/"+options.shot;
                if(options.pose!=null)suffix+="/"+options.pose;
                if(options.demand)suffix+="/"+options.demand;
            }
            if(mode==="demo"&&slug==="lightwell"&&options.opening!=null){
                suffix="/"+options.opening;
                if(options.view==="globe"){
                    suffix+="/globe/"+(options.bounces??4);
                    if(options.mode==="detail")suffix+="/detail";
                    else if(options.mode==="motion")suffix+="/motion"+(options.links==="0"?"/standard":"");
                }else if(options.view==="rails"){
                    suffix+="/rails/"+(options.probes||"adaptive");
                    if(options.mode==="tilt")suffix+="/tilt";
                }
            }
            if(mode==="demo"&&slug==="sundial"&&options.view){
                suffix="/"+options.view;
                if(options.mode)suffix+="/"+options.mode;
            }
            if(mode==="demo"&&slug==="dynamo"&&options.view){
                suffix="/"+options.view+(["base","layers"].includes(options.finish)?"/"+options.finish:"");
            }
            if(mode==="demo"&&slug==="afterimage"&&options.view){
                suffix="/"+options.view+(options.trace==="standard"?"/standard":"");
            }
            writeHash(mode+"/"+slug+(mode==="run"&&!scene.single?"/"+quality+suffix:suffix),replace);
        }
        $("problem").hidden=true;
        const destination=returnTo.startsWith("upgrades/")?"Upgrades":
            returnTo.startsWith("compare/")?"Compare":returnTo==="physics"?"Physics Lab":returnTo==="demos"?"Demos":"Gallery";
        $("return").querySelector("span").textContent=destination;
        $("return").setAttribute("aria-label","Back to "+destination);
        $("playing").textContent=name;
        $("restart-lab").hidden=!scene.physics;
        renderer.hidden=true;
        renderer.options[0].textContent="Auto";
        $("kind").textContent=extra?"Demo":isFilm?"Film":"Live";
        $("playerNext").title=extra?"Next demo":"Next scene ]";
        $("playerPrev").setAttribute("aria-label",extra?"Previous demo":"Previous scene");
        $("playerNext").setAttribute("aria-label",extra?"Next demo":"Next scene");
        $("playerNext").querySelector(".wide").textContent=extra?" demo":" scene";
        document.title=name+" · "+$("kind").textContent+" · Schwartz";
        const el=document.createElement(isFilm?"video":"iframe");
        const item=active={el,mode,scene,options};
        if(isFilm){
            el.controls=true;el.playsInline=true;el.autoplay=true;
            el.setAttribute("aria-label",name+" rendered in Schwartz");
            el.poster=artwork(slug,"hero");
            el.onerror=()=>{if(active===item)problem("Your browser couldn’t load the film. You can try the live scene instead.")};
            el.onended=()=>{if(active===item&&$("auto").checked)advance(1)};
            el.src=moviePath(scene);
        }else{
            el.title=name+" · Schwartz";
            el.allow="autoplay; fullscreen; gamepad";
            el.allowFullscreen=true;
            el.onload=()=>{
                if(active!==item)return;
                // The project launcher focuses its sandboxed game on load.
                // Focusing the outer frame here steals keyboard input from it.
                if(!scene.physics||!scene.project)el.focus({preventScroll:true});
                if(extra||offline)clearTimeout(item.startup);
                if(extra)try{
                    el.contentWindow.addEventListener("keydown",event=>{
                        if(event.code==="Escape"&&!event.defaultPrevented&&active===item&&!el.contentDocument.pointerLockElement)back();
                    });
                }catch{}
            };
            let path=scene.url||(extra?(offline?"../"+name+".html":"extras/"+slug+".html"):livePath(scene,quality,options));
            if(extra&&dualDemo(slug)){
                const params=new URLSearchParams(options);
                const hash=window.libraryData.builds?.[slug];
                if(hash&&!offline)params.set("v",hash);
                if(renderer.value!=="auto")params.set("backend",renderer.value);
                if(params.size)path+="?"+params;
            }
            el.src=path;
            item.startup=setTimeout(()=>{if(active===item)problem("The scene took too long to start. Check the connection and try again.")},160000);
        }
        $("screen").replaceChildren(el);
        if(isFilm)el.play().catch(()=>{
            if(item!==active)return;
            el.muted=true;el.play().catch(()=>{});
        });
    }
    $("restart-lab").onclick=()=>{
        if(active?.scene.physics)launch(active.scene,"demo",{},true);
    };
    function advance(direction){
        if(!active)return;
        const group=active.scene.physics?physics:active.scene.extra?others:scenes;
        const next=(group.indexOf(active.scene)+direction+group.length)%group.length;
        if(group===scenes)select(next);
        if(returnTo!=="demos"&&returnTo!=="physics")returnTo="";
        launch(group[next],active.mode,{},true);
    }
    $("run").onclick=()=>{returnTo="";launch(scenes[selected],"run")};
    $("watch").onclick=()=>{returnTo="";launch(scenes[selected],"watch")};
    $("playerNext").onclick=()=>advance(1);
    $("playerPrev").onclick=()=>advance(-1);
    function switchRenderer(item){
        if(item===active&&canSwitch(item))launch(item.scene,item.mode,item.options,true,false);
    }
    renderer.onchange=()=>{
        const item=active;
        if(!canSwitch(item))return;
        // A final control change may still be queued across the iframe
        // boundary, especially for file:// players in a separate process.
        if(!["lightwell","dynamo"].includes(item.scene.slug)||!item.ready)return switchRenderer(item);
        clearTimeout(item.switchTimer);
        item.switchTimer=setTimeout(()=>switchRenderer(item),500);
        item.el.contentWindow.postMessage({type:"schwartz:controls"},offline?"*":location.origin);
    };
    $("retry").onclick=()=>{
        if(!active)return;
        if(active.mode==="run")setQuality("compact");
        launch(active.scene,active.mode,active.options,true);
    };
    $("fallback").onclick=()=>{
        if(active)launch(active.scene,active.mode==="run"?"watch":"run",{},true);
    };
    function full(){
        if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});
        else document.documentElement.requestFullscreen?.().catch(()=>{});
    }
    $("fullscreen").onclick=full;
    $("fullscreen").hidden=!document.fullscreenEnabled;
    document.addEventListener("fullscreenchange",()=>{
        $("fullscreen").querySelector("use").setAttribute("href",document.fullscreenElement?"#shrink":"#full");
    });
    window.addEventListener("message",e=>{
        if(!active||active.el.contentWindow!==e.source||(!offline&&e.origin!==location.origin))return;
        const item=active;
        switch(e.data?.type){
            case "schwartz:ready":{
                clearTimeout(item.startup);item.ready=true;
                const backend=e.data.backend;
                if(canSwitch(item)&&(backend==="webgpu"||backend==="webgl2")){
                    renderer.options[0].textContent="Auto · "+(backend==="webgpu"?"WebGPU":"WebGL 2");
                    renderer.hidden=false;
                }
                break;
            }
            case "schwartz:dynamo":
                if(item.scene.slug==="dynamo"){
                    if([1,2,3,4].includes(e.data.view))item.options.view=String(e.data.view);
                    if(["base","graph","layers"].includes(e.data.finish))item.options.finish=e.data.finish;
                    if(e.data.paused===true)item.options.paused="1";
                    else delete item.options.paused;
                    if(e.data.snapshot===true&&item.switchTimer)switchRenderer(item);
                }
                break;
            case "schwartz:station":
                if(item.scene.slug==="afterimage"){
                    if([1,2,3,4].includes(e.data.view))item.options.view=String(e.data.view);
                    if(["standard","hierarchical"].includes(e.data.trace))item.options.trace=e.data.trace;
                }
                break;
            case "schwartz:opening":
                if(item.scene.slug==="lightwell"&&Number.isInteger(e.data.opening)&&e.data.opening>=0&&e.data.opening<=100){
                    item.options.opening=e.data.opening;
                    if(["mirror","globe","rails"].includes(e.data.view))item.options.view=e.data.view;
                    if([0,1,2,4].includes(e.data.bounces))item.options.bounces=e.data.bounces;
                    if(["regular","adaptive","reference"].includes(e.data.probes))item.options.probes=e.data.probes;
                    if(e.data.moving===true){
                        item.options.mode="motion";
                        item.options.links=e.data.reuse?"1":"0";
                    }else if(e.data.detail===true)item.options.mode="detail";
                    else if(e.data.tilt===true)item.options.mode="tilt";
                    else delete item.options.mode;
                    if(e.data.snapshot===true&&item.switchTimer)switchRenderer(item);
                }
                break;
            case "schwartz:error":
                if(canSwitch(item)&&renderer.value!=="auto")renderer.hidden=false;
                problem(e.data.message);break;
            case "schwartz:loop":if($("auto").checked)advance(1);break;
            case "schwartz:back":back();break;
            case "schwartz:next":advance(1);break;
            case "schwartz:prev":advance(-1);break;
            case "schwartz:full":full();break;
            case "schwartz:progress":
                clearTimeout(item.startup);
                item.startup=setTimeout(()=>{if(active===item)problem("The download stalled. Please try again.")},100000);
        }
    });
    function updatePair(publish=false){
        const position=Number($("reveal").value)/10;
        $("slider").style.setProperty("--pos",position+"%");
        $("reveal").setAttribute("aria-valuetext",Math.round(position)+"% Unreal");
        $("slider").querySelector(".ue").hidden=position<19;
        $("sc-label").hidden=position>82;
        if(!publish)return;
        for(const b of document.querySelectorAll("[data-angle]"))b.setAttribute("aria-pressed",angle===b.dataset.angle);
        for(const b of document.querySelectorAll("[data-light]"))b.setAttribute("aria-pressed",light===b.dataset.light);
        $("unreal").src="media/"+angle+"-unreal.webp";
        $("ours").src="media/"+angle+"-"+light+".webp";
        $("pair-note").textContent=light==="day"?
            "Drag to compare the same 1080p camera. Unreal uses Lumen. Schwartz mixes baked lighting with real-time bounce. Exposure, materials and sky differ.":
            "Same camera, different lighting. The Schwartz night version adds rain, wet asphalt and 17 lights. Unreal shows the original daylight scene.";
    }
    $("reveal").oninput=()=>updatePair();
    // An invisible native range keeps arrow keys and voice controls available.
    // Direct pointer positioning also lets touch users start anywhere.
    const seek=e=>{
        const rect=$("slider").getBoundingClientRect();
        $("reveal").value=Math.round((e.clientX-rect.x)*1000/rect.width);updatePair();
    };
    $("reveal").onpointerdown=e=>{
        e.preventDefault();e.target.focus();e.target.setPointerCapture(e.pointerId);seek(e);
    };
    $("reveal").onpointermove=e=>{if(e.target.hasPointerCapture(e.pointerId))seek(e)};
    for(const b of document.querySelectorAll("[data-angle]"))b.onclick=()=>{
        angle=b.dataset.angle;updatePair(true);writeHash("compare/"+angle+"/"+light,true);
    };
    for(const b of document.querySelectorAll("[data-light]"))b.onclick=()=>{
        light=b.dataset.light;updatePair(true);writeHash("compare/"+angle+"/"+light,true);
    };
    $("run-angle").onclick=()=>{
        returnTo="compare/"+angle+"/"+light;
        select(0);launch(scenes[0],"run",{camera:angle==="street"?"1":"2",light});
    };
    // Do not request comparison frames until someone opens this upgrade.
    const upgrades=(Array.isArray(window.libraryData.upgrades)?window.libraryData.upgrades:[])
        .filter(s=>Number.isInteger(s?.id)&&s.title&&Array.isArray(s.views))
        .map(s=>({...s,views:s.views.filter(v=>v?.before&&v.after&&v.title)}))
        .filter(s=>s.views.length).sort((a,b)=>a.id-b.id);
    let step=null,viewIndex=0,request=0;
    const divider=$("upgrade-reveal"), picker=$("step-list");
    const display=document.querySelectorAll("[data-show]");
    if(upgrades.length){
        $("upgrade-link").hidden=false;
        $("upgrade-link").href="#upgrades/"+upgrades[0].id;
        for(const s of upgrades)picker.add(new Option(two(s.id)+" · "+s.title,s.id));
        picker.disabled=upgrades.length===1;
        $("step-prev").hidden=$("step-next").hidden=picker.disabled;
    }
    // One decoder keeps the two renders in lockstep. Each encoded frame
    // has the before view on top and the after view at the bottom.
    const motion=$("upgrade-motion"),playPair=$("upgrade-play");
    let clip=null,loop=0;
    function pairLabel(playing){
        playPair.setAttribute("aria-pressed",playing);
        playPair.querySelector("span").textContent=playing?"Pause":"Play";
        playPair.title=playing?"Pause both cameras":"Play both cameras";
    }
    function stopPair(){
        ++loop;
        const old=clip;
        clip=null;
        if(old){
            old.pause();
            old.removeAttribute("src");
            old.load();
        }
        motion.hidden=true;
        motion.width=motion.height=0;
        pairLabel(false);
    }
    function paintPair(){
        if(!clip||clip.readyState<2)return;
        const w=clip.videoWidth,h=clip.videoHeight/2;
        if(motion.width!==w||motion.height!==h){motion.width=w;motion.height=h}
        const ctx=motion.getContext("2d",{alpha:false});
        const x=Math.round(w*Number(divider.value)/100);
        if(x)ctx.drawImage(clip,0,0,x,h,0,0,x,h);
        if(x<w)ctx.drawImage(clip,x,h,w-x,h,x,0,w-x,h);
        motion.hidden=false;
    }
    playPair.onclick=()=>{
        const url=step.views[viewIndex].motion;
        if(!url)return;
        const id=++loop;
        if(clip&&!clip.paused){clip.pause();pairLabel(false);return}
        const v=clip||document.createElement("video");
        const failed=()=>{
            if(clip!==v)return;
            stopPair();
            $("upgrade-error").textContent="Video unavailable. You can still compare the frames.";
            $("upgrade-error").hidden=false;
        };
        if(!clip){
            clip=v;
            v.playsInline=true;v.muted=true;v.loop=true;
            v.onerror=failed;
            v.src=url;
        }
        $("upgrade-error").hidden=true;
        pairLabel(true);
        const tick=()=>{
            if(clip!==v||id!==loop||v.paused)return;
            paintPair();
            if(v.requestVideoFrameCallback)v.requestVideoFrameCallback(tick);
            else requestAnimationFrame(tick);
        };
        v.play().then(tick).catch(e=>{if(e.name!=="AbortError")failed()});
    };
    function split(value){
        divider.value=value;
        if(clip)paintPair();
        const pos=Number(divider.value);
        $("upgrade-stage").style.setProperty("--pos",pos+"%");
        divider.setAttribute("aria-valuetext",pos+"% before, "+(100-pos)+"% after");
        $("upgrade-stage").querySelector(".split").hidden=pos===0||pos===100;
        $("before-label").hidden=pos<23;
        $("after-label").hidden=pos>77;
        for(const button of display){
            const selected=button.dataset.show==="50"?pos>0&&pos<100:pos===Number(button.dataset.show);
            button.setAttribute("aria-pressed",selected);
        }
    }
    for(const button of display)button.onclick=()=>split(button.dataset.show);
    divider.oninput=()=>split(divider.value);
    const drag=e=>{
        const rect=divider.getBoundingClientRect();
        split(Math.round((e.clientX-rect.left)*100/rect.width));
    };
    divider.onpointerdown=e=>{
        if(!e.isPrimary||e.button!==0)return;
        e.preventDefault();divider.focus({preventScroll:true});
        divider.setPointerCapture(e.pointerId);drag(e);
    };
    divider.onpointermove=e=>{if(divider.hasPointerCapture(e.pointerId))drag(e)};
    function frame(src,alt){
        const image=new Image();
        image.alt=alt;
        image.src=src;
        return image.decode().then(()=>image);
    }
    async function readFrames(){
        const ticket=++request;
        const view=step.views[viewIndex],label=(view.scene||step.scene)+" · "+view.title+" · "+step.title;
        stopPair();
        playPair.hidden=!view.motion;
        $("upgrade-error").hidden=true;
        $("upgrade-stage").hidden=true;
        $("upgrade-wait").hidden=false;
        $("upgrade-retry").hidden=true;
        $("upgrade-status").textContent="Loading both frames…";
        try{
            const pair=await Promise.all([frame(view.before,"Before · "+label),frame(view.after,"After · "+label)]);
            if(ticket!==request)return;
            $("upgrade-images").replaceChildren(...pair);
            $("upgrade-stage").hidden=false;
            $("upgrade-wait").hidden=true;
        }catch{
            if(ticket!==request)return;
            $("upgrade-status").textContent="The comparison couldn’t load.";
            $("upgrade-retry").hidden=false;
        }
    }
    $("upgrade-retry").onclick=readFrames;
    $("upgrades").addEventListener("close",()=>{
        if($("upgrades").open)return;
        stopPair();
        ++request;
        $("upgrade-images").replaceChildren();
    });
    function inspect(item,index=0){
        if(step!==item){
            step=item;
            picker.value=step.id;
            $("step-number").textContent=two(step.id);
            $("step-title").textContent=step.title;
            $("upgrade-caption").textContent=step.caption||"";
            const views=$("upgrade-views");
            views.hidden=step.views.length===1;
            views.replaceChildren(...step.views.map((v,i)=>{
                const b=document.createElement("button");
                b.textContent=v.title;
                b.onclick=()=>inspect(step,i);
                return b;
            }));
        }
        viewIndex=index;
        const view=step.views[index];
        Array.from($("upgrade-views").children).forEach((b,i)=>b.setAttribute("aria-pressed",i===index));
        $("upgrade-note").textContent=view.note||"";
        $("upgrade-scene").textContent=(view.scene||step.scene)+" · "+view.title;
        const scene=[...scenes,...others].find(s=>s.name===(view.scene||step.scene))
            ||[...scenes,...others].find(s=>s.slug===(view.slug||step.slug));
        const run=$("upgrade-open");
        run.hidden=!scene;
        run.onclick=scene?()=>{
            returnTo="upgrades/"+step.id+(index?"/"+(index+1):"");
            const options={};
            if(scene.extra){
                if(view.opening!=null)options.opening=view.opening;
                if(view.bounces!=null)options.bounces=view.bounces;
                if(view.probes)options.probes=view.probes;
                if(view.view)options.view=view.view;
                if(scene.slug==="dynamo"){
                    options.paused="1";
                    if(view.finish)options.finish=view.finish;
                }
                if(view.mode)options.mode=view.mode;
                return launch(scene,"demo",options);
            }
            if(view.camera)Object.assign(options,{camera:view.camera,light:view.light||"day"});
            if(view.weather)options.weather=view.weather;
            if(view.rays)options.rays=view.rays;
            if(view.lighting)options.lighting=view.lighting;
            if(view.bounces)options.bounces=view.bounces;
            if(view.adaptive)options.adaptive=1;
            if(view.ao)options.ao=view.ao;
            if(view.aoView)options.aoView=1;
            if(view.shot)Object.assign(options,{geometry:"stream",shot:view.shot,pose:view.pose});
            if(view.look)Object.assign(options,{geometry:"stream",look:view.look});
            select(scenes.indexOf(scene));
            launch(scene,"run",options);
        }:null;
        document.title=step.title+" · Upgrades · Schwartz";
        writeHash("upgrades/"+step.id+(index?"/"+(index+1):""),true);
        split(50);readFrames();
    }
    picker.onchange=()=>inspect(upgrades[picker.selectedIndex]);
    function changeStep(delta){
        const i=(upgrades.indexOf(step)+delta+upgrades.length)%upgrades.length;
        inspect(upgrades[i]);
    }
    $("step-prev").onclick=()=>changeStep(-1);
    $("step-next").onclick=()=>changeStep(1);
    function demoCard(g,host){
        const b=document.createElement("button");
        b.innerHTML='<img loading="lazy" alt=""><span><b></b><small></small></span>'+icon("play");
        b.firstElementChild.src=g.thumb||"media/"+g.slug+"-thumb.webp";
        b.querySelector("b").textContent=g.name;
        b.querySelector("small").textContent=g.description+" · "+mb(g.bytes);
        b.onclick=()=>{returnTo="demos";launch(g,"demo")};
        host.append(b);
    }
    for(const g of others)demoCard(g,$("games"));
    const moreLink=document.querySelector('[href="#demos"]');
    moreLink.hidden=!others.length;
    // Each player is standalone. The lab only loads its small manifest on startup.
    if(!offline)fetch("physics/demos.json",{cache:"no-cache"}).then(res=>res.ok?res.json():[]).then(entries=>{
        if(!entries.length)return;
        for(const entry of entries){
            const g={...entry,extra:true,physics:true,thumb:"physics/"+entry.thumb,url:"physics/"+entry.url};
            physics.push(g);
            const b=document.createElement("button");
            b.innerHTML='<img loading="lazy" alt=""><span class="lab-title"><b></b><small></small></span><span class="lab-hint"></span><span class="lab-play">'+icon("play")+'</span>';
            b.firstElementChild.src=g.thumb;
            b.querySelector("b").textContent=g.name;
            if(g.new){
                const tag=document.createElement("span");
                tag.className="lab-new";
                tag.textContent="New";
                b.append(tag);
            }
            b.title=g.stat+" · "+g.description;
            b.querySelector("small").textContent=g.bytes<1e6?mb(g.bytes):(g.bytes/1e6).toFixed(2)+" MB";
            b.querySelector(".lab-hint").textContent=g.description;
            b.onclick=()=>{returnTo="physics";launch(g,"demo")};
            $("lab-cards").append(b);
        }
        $("physics-link").hidden=false;
        $("lab-entry").querySelector("img").src=physics[0].thumb;
        $("lab-entry").querySelector("span").textContent=physics.length+" interactive physics demos";
        $("lab-entry").hidden=false;
        const [view,id]=hash();
        if(view==="physics"||view==="demo"&&physics.some(g=>g.slug===id))route();
    }).catch(()=>{});
    // The toolkit is an independent bundle. Older and offline galleries can run without it.
    if(!offline)fetch("toolkit/demos.json").then(response=>response.ok?response.json():[]).then(entries=>{
        if(!entries.length)return;
        const demos=entries.map(g=>({...g,extra:true,thumb:"toolkit/"+g.thumb,url:"toolkit/"+g.url}));
        others.unshift(...demos);
        for(const g of demos)demoCard(g,$("agent-cards"));
        $("agent-games").hidden=false;
        $("toolkit-link").href="toolkit/";
        moreLink.hidden=false;
        const [view,id]=hash();
        if(view==="demo"&&demos.some(g=>g.slug===id)||view==="demos"&&!$("library").open)route();
    }).catch(()=>{});
    function route(){
        const [view,id,detail,cam,lighting,option,demand,layer]=hash();
        returnTo="";
        if(view==="compare"){
            stop();
            angle=id==="bridge"?"bridge":"street";
            light=detail==="rain"?"rain":"day";
            showDialog($("pair"));updatePair(true);
            document.title="Compare renders · Lower Sector";
        }else if(view==="upgrades"&&upgrades.length){
            stop();
            const item=upgrades.find(s=>s.id===Number(id))||upgrades[0];
            const index=Number(detail)-1;
            inspect(item,item.views[index]?index:0);
            showDialog($("upgrades"));
        }else if(view==="physics"&&physics.length){
            stop();showDialog($("physics"));document.title="Physics Lab · Schwartz Engine";
        }else if(view==="demo"&&physics.some(s=>s.slug===id)){
            returnTo="physics";launch(physics.find(s=>s.slug===id),"demo",{},false,false);
        }else if(view==="demos"&&others.length){
            stop();showDialog($("library"));document.title="More demos · Schwartz Engine";
        }else if(view==="demo"&&others.some(s=>s.slug===id)){
            const options={};
            if(id==="lightwell"&&/^\d{1,3}$/.test(detail)&&Number(detail)<=100){
                options.opening=Number(detail);
                if(cam==="globe"){
                    options.view=cam;
                    if(["0","1","2","4"].includes(lighting))options.bounces=Number(lighting);
                    if(option==="detail")options.mode=option;
                    if(option==="motion"){
                        options.mode=option;
                        options.links=demand==="standard"?"0":"1";
                    }
                }else if(cam==="rails"){
                    options.view=cam;
                    if(["regular","adaptive","reference"].includes(lighting))options.probes=lighting;
                    if(option==="tilt")options.mode=option;
                }
            }
            if(id==="sundial"&&["aerial","pergola"].includes(detail)){
                options.view=detail;
                if(["coverage","cascades"].includes(cam))options.mode=cam;
            }
            if(id==="dynamo"&&/^[1-4]$/.test(detail)){
                options.view=detail;
                options.paused="1";
                if(["base","layers"].includes(cam))options.finish=cam;
            }
            if(id==="afterimage"&&/^[1-4]$/.test(detail)){
                options.view=detail;
                if(cam==="standard")options.trace=cam;
            }
            returnTo="demos";launch(others.find(s=>s.slug===id),view,options,false,false);
        }else if(["run","watch","demo"].includes(view)&&scenes.some(s=>s.slug===id)){
            const at=scenes.findIndex(s=>s.slug===id);
            select(at);if(view==="run"&&!scenes[at].single)setQuality(detail);
            const opts={};
            if(id==="ocean-research"&&["clear","cloudy","fog","rain","storm","heavy-storm"].includes(detail))
                opts.weather=detail;
            if(at===0&&["1","2"].includes(cam)){
                opts.camera=cam;opts.light=lighting==="day"?"day":"rain";
                returnTo="compare/"+(cam==="1"?"street":"bridge")+"/"+opts.light;
            }
            const diagnostic=opts.camera?option:cam;
            if(id==="lower-sector"&&["classic","cards","probes","gloss","coverage"].includes(diagnostic))
                opts.lighting=diagnostic;
            if(id==="lower-sector"&&diagnostic==="hierarchical")opts.rays=diagnostic;
            if(id==="lower-sector"){
                const count=opts.camera?demand:lighting;
                if(diagnostic==="contact"){
                    opts.ao=["standard","half","full","off"].includes(count)?count:"half";
                    if((opts.camera?layer:option)==="mask")opts.aoView=1;
                }
                if(["bounces","links","combined"].includes(diagnostic))
                    opts.bounces=["1","2","4"].includes(count)?count:"2";
                if(diagnostic==="links"||diagnostic==="combined")opts.links=1;
                if(diagnostic==="adaptive"||diagnostic==="combined")opts.adaptive=1;
                if(diagnostic==="graph"||diagnostic==="combined")opts.graph=1;
                if(diagnostic==="combined")opts.rays="hierarchical";
            }
            if(id==="smugglers-cove"&&["stream","roots","pages","resident"].includes(cam)){
                opts.geometry=cam;
                if(["rowboat","shore","lagoon","bay"].includes(lighting)){
                    opts.look=lighting;
                    if(["traversal","feedback"].includes(option))opts.demand=option;
                }
                if(/^[1-8]$/.test(lighting)){
                    opts.shot=lighting;
                    if(/^\d{1,2}(\.\d{1,3})?$/.test(option))opts.pose=option;
                    if(opts.pose!=null&&["traversal","feedback"].includes(demand))opts.demand=demand;
                }
            }
            launch(scenes[at],view==="demo"?"run":view,opts,false,false);
        }else{
            hideDialogs();
            select(Math.max(0,scenes.findIndex(s=>s.slug===view)));
        }
    }
    document.addEventListener("keydown",e=>{
        if(e.metaKey||e.altKey||e.ctrlKey||e.repeat)return;
        if(active){
            if(e.code==="BracketLeft")advance(-1);
            if(e.code==="BracketRight")advance(1);
            return;
        }
        if($("upgrades").open&&upgrades.length>1){
            if(e.code==="BracketLeft")changeStep(-1);
            if(e.code==="BracketRight")changeStep(1);
        }
        if(open())return;
        if(e.code==="Escape")qualityMenu(false);
        if(e.code==="ArrowLeft"||e.code==="ArrowRight"){
            e.preventDefault();select(selected+(e.code==="ArrowLeft"?-1:1),true);
            if(e.target.closest("#cards"))cards[selected].focus();
        }
        if(e.code==="Enter"&&e.target===document.body)$("run").click();
    });
    for(const a of document.querySelectorAll('.mast a[href^="#"]')){
        a.addEventListener("click",event=>{
            if(event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return;
            event.preventDefault();
            writeHash(a.hash.slice(1));route();
        });
    }
    window.addEventListener("hashchange",route);
    window.addEventListener("pagehide",e=>{if(!e.persisted)stop()});
    select(0);
    route();
})();
