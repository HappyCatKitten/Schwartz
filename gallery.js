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
    const hasFilm=s=>!window.libraryData.films||window.libraryData.films.includes(s.slug);
    const others=extras.map(([slug,name,description,bytes])=>({slug,name,description,bytes,extra:true}));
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
    let angle="street",light="day",returnTo="";
    const dialogs=[$("pair"),$("library"),$("player")];
    const open=()=>dialogs.find(e=>e.open);
    const buttonFocus=()=>document.activeElement?.matches("button,a")?document.activeElement:null;
    const galleryURL=()=>scenes[selected].slug;
    function setQuality(q){
        quality=q==="full"?"full":"compact";
        const s=sizes[scenes[selected].slug];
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
    const cards=scenes.map((s,i)=>{
        const el=document.createElement("button");
        el.className="card";
        el.setAttribute("aria-label","Select "+s.name);
        el.innerHTML='<img alt="" src="media/'+s.slug+'-thumb.webp"><span class="num">'+two(i+1)+'</span><b>'+s.name+'</b><span class="indicator">'+icon("check")+'</span>';
        el.onclick=()=>select(i,true);
        $("cards").append(el);
        return el;
    });
    function select(i,change=false){
        selected=(i+scenes.length)%scenes.length;
        const s=scenes[selected];
        if(change)writeHash(s.slug,true);
        const ticket=++serial;
        const hero=$("hero"),path="media/"+s.slug+"-hero.webp";
        if(hero.getAttribute("src")!==path){
            const next=new Image();
            next.alt="";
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
        $("title").classList.toggle("long",selected===2);
        $("blurb").textContent=s.description;
        $("watch").hidden=!hasFilm(s);
        $("source").href=s.credit;
        $("source").textContent=s.artist;
        $("index").textContent=two(selected+1)+" / "+two(scenes.length);
        for(let k=0;k<cards.length;k++)cards[k].setAttribute("aria-pressed",k===selected);
        document.title=s.name+" · Schwartz Engine";
        setQuality(quality);
    }
    $("forward").onclick=()=>select(selected+1,true);
    $("backward").onclick=()=>select(selected-1,true);
    const livePath=(s,q,options)=>{
        const base=offline?s.dir+"/"+s.dir+(q==="compact"?" Compact":"")+".html":"scenes/"+s.slug+"/index.html";
        const query=new URLSearchParams({quality:q,...options});
        const build=window.libraryData.builds?.[s.slug];
        if(build)query.set("v",build);
        return base+"?"+query;
    };
    const moviePath=s=>offline?s.dir+"/"+s.dir+".mp4":"films/"+s.slug+".mp4";
    function stop(){
        const current=active;
        active=null;
        if(!current)return;
        const {el}=current;
        clearTimeout(current.startup);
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
        $("retry").textContent=quality==="full"&&active.mode==="run"?"Try compact":"Try again";
    }
    function launch(scene,mode,options={},replace=false,update=true){
        if(mode==="watch"&&!hasFilm(scene))mode="run";
        const {name,slug,extra}=scene;
        stop();showDialog($("player"));
        const isFilm=mode==="watch";
        if(update){
            const suffix=options.camera?"/"+options.camera+"/"+options.light:"";
            writeHash(mode+"/"+slug+(mode==="run"?"/"+quality+suffix:""),replace);
        }
        $("problem").hidden=true;
        $("playing").textContent=name;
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
            el.poster="media/"+slug+"-hero.webp";
            el.onerror=()=>{if(active===item)problem("Your browser couldn’t load the film. You can try the live scene instead.")};
            el.onended=()=>{if(active===item&&$("auto").checked)advance(1)};
            el.src=moviePath(scene);
        }else{
            el.title=name+" · Schwartz";
            el.allow="autoplay; fullscreen; gamepad";
            el.allowFullscreen=true;
            el.onload=()=>{
                if(active!==item)return;
                el.focus({preventScroll:true});
                if(extra||offline)clearTimeout(item.startup);
                if(extra)try{
                    el.contentWindow.addEventListener("keydown",event=>{
                        if(event.code==="Escape"&&!event.defaultPrevented&&active===item&&!el.contentDocument.pointerLockElement)back();
                    });
                }catch{}
            };
            el.src=extra?(offline?"../"+name+".html":"extras/"+slug+".html"):livePath(scene,quality,options);
            item.startup=setTimeout(()=>{if(active===item)problem("The scene took too long to start. Try compact mode or watch the film.")},160000);
        }
        $("screen").replaceChildren(el);
        if(isFilm)el.play().catch(()=>{
            if(item!==active)return;
            el.muted=true;el.play().catch(()=>{});
        });
    }
    function advance(direction){
        if(!active)return;
        const group=active.scene.extra?others:scenes;
        const next=(group.indexOf(active.scene)+direction+group.length)%group.length;
        if(group===scenes)select(next);
        if(returnTo!=="demos")returnTo="";
        launch(group[next],active.mode,{},true);
    }
    $("run").onclick=()=>{returnTo="";launch(scenes[selected],"run")};
    $("watch").onclick=()=>{returnTo="";launch(scenes[selected],"watch")};
    $("playerNext").onclick=()=>advance(1);
    $("playerPrev").onclick=()=>advance(-1);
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
            case "schwartz:ready":clearTimeout(item.startup);item.ready=true;break;
            case "schwartz:error":problem(e.data.message);break;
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
    for(const g of others){
        const b=document.createElement("button");
        b.innerHTML='<img loading="lazy" src="media/'+g.slug+'-thumb.webp" alt=""><span><b>'+g.name+'</b><small>'+g.description+' · '+mb(g.bytes)+'</small></span>'+icon("play");
        b.onclick=()=>{returnTo="demos";launch(g,"demo")};
        $("games").append(b);
    }
    if(!others.length)document.querySelector('[href="#demos"]').hidden=true;
    function route(){
        const [view,id,detail,cam,lighting]=hash();
        returnTo="";
        if(view==="compare"){
            stop();
            angle=id==="bridge"?"bridge":"street";
            light=detail==="rain"?"rain":"day";
            showDialog($("pair"));updatePair(true);
            document.title="Compare renders · Lower Sector";
        }else if(view==="demos"&&others.length){
            stop();showDialog($("library"));document.title="More demos · Schwartz Engine";
        }else if(view==="demo"&&others.some(s=>s.slug===id)){
            returnTo="demos";launch(others.find(s=>s.slug===id),view,{},false,false);
        }else if(["run","watch"].includes(view)&&scenes.some(s=>s.slug===id)){
            const at=scenes.findIndex(s=>s.slug===id);
            select(at);if(view==="run")setQuality(detail);
            const opts={};
            if(at===0&&["1","2"].includes(cam)){
                opts.camera=cam;opts.light=lighting==="day"?"day":"rain";
                returnTo="compare/"+(cam==="1"?"street":"bridge")+"/"+opts.light;
            }
            launch(scenes[at],view,opts,false,false);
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
