"use strict";
(() => {
const $ = id => document.getElementById(id);
const select = (group, active) => {
    for(const button of $(group).querySelectorAll('button'))
        button.setAttribute('aria-pressed',String(button===active));
};
for(const button of $('passes').children) button.onclick=()=>{
    select('passes',button);
    $('pass').src='media/orbiter-'+button.dataset.pass+'.webp';
    $('pass').alt='Orbiter · '+button.textContent+' pass rendered by Schwartz';
};

// Each example is one ordered sequence. Both the CLI and MCP views use the same arguments.
const guide='https://github.com/HappyCatKitten/Schwartz/blob/main/';
const assetGuide=guide+'tools/agent/assets_usage.md';
const dock='Start from the engine directory. Run python examples/agent/demo.py dock once to create the project.';
const frame={camera:'scene',width:1280,height:720};
const examples=[
{
    name:"Visual inspector",icon:"M2 12Q12 -4 22 12Q12 28 2 12ZM9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
    title:"Inspect a model from eight angles",
    info:"Review the silhouette, camera position and draw calls for each view. Your agent receives an image sheet alongside the JSON measurements.",
    prompt:"In the dock project, inspect Orbiter from eight evenly spaced angles at 10 degrees elevation. Check the turbines, antenna and landing struts for clipping. Return the gallery and list anything that needs a closer look.",
    image:"inspector",report:"Reports/Inspection/",context:dock,
    calls:[['inspect',{focus:'orbiter',angles:8,elevation:10,width:1440,height:810,out:'views'}]]
},{
    name:"Visual regression",icon:"M3 4H21V20H3ZM12 2V22M7 10L5 12L7 14M17 10L19 12L17 14",
    title:"Find the change in a frame",
    info:"Moving Orbiter up 30 cm changed 31.06% of the pixels against a 1% limit. The orange mask shows exactly where. Use the wipe in the report to see the shift.",
    prompt:"In dock, compare the authored camera against the approved dock baseline. Show the changed pixels and the cause of any failure. Preserve the approved images.",
    image:"regression",report:"Reports/Regression/",
    context:"Requires an approved dock baseline. See the visual test walkthrough in the setup guide. The comparison never approves changes.",
    calls:[['test',{visual:true,baseline:'dock',out:'regression'}]]
},{
    name:"Profiler",icon:"M3 20H21M5 16V10M12 16V4M19 16V7",
    title:"Check the frame budget",
    info:"Read 120 measured frames, then compare CPU and GPU timings. The geometry list counts triangles at one camera pose. Throughput varies with your machine.",
    prompt:"Benchmark dock at 960 × 540 over 120 frames with Orbiter in focus. Report the 95th percentile CPU and GPU frame times when available. Rank expensive passes and propose one change to test.",
    image:"benchmark",report:"Reports/Benchmark/",context:dock,
    calls:[['benchmark',{focus:'orbiter',frames:120,width:960,height:540}]]
},{
    name:"Playtester",icon:"M3 12l5 5L21 4M4 21H20",
    title:"Play through the objective",
    info:"Six scripted checks follow the player from landing to collecting the core and reaching the exit. Select a step in the report to inspect its inputs and resulting position.",
    prompt:"Create a fresh Relay starter project and run its six-step playtest. Verify the player collects one core and wins. If any step fails, show the inputs and expected and actual state.",
    image:"playtest",report:"Reports/Playtest/",project:"relay",
    context:"Start in an empty workspace. The starter includes playtest.json. Play the same level in Showcase → More demos → Relay.",
    calls:[['new',{path:'relay',title:'Relay'}],['playtest',{}]]
},{
    name:"Cinematic director",icon:"M3 5H16V19H3ZM16 10L22 7V17L16 14Z",
    title:"Record a camera move",
    info:"Four keyframes carry the camera past the turbines and back to the opening pose. This five-second shot contains 120 frames rendered by the engine.",
    prompt:"Use flight.json in dock to record five seconds at 24 fps and 1440 × 810. Verify that the MP4 contains 120 frames. Return the film and its render report.",
    video:"orbiter.mp4",link:"Open MP4",report:"orbiter.mp4",context:dock+" Recording requires FFmpeg with libx264.",
    calls:[['record',{path:'flight.json',seconds:5,fps:24,width:1440,height:810}]]
},{
    name:"Unreal conversion",icon:"M5 4H19V12M4 16V21H20V16M12 8V17M8 13L12 17L16 13",
    title:"Convert a static Unreal map",
    info:"Michael Altuna’s Lower Sector brought over 1,348 mesh placements. Review the missing decals and material approximations. Blueprints and C++ gameplay need separate porting.",
    prompt:"Read the exported Lower Sector scene.json, convert its static geometry and cameras to a new Schwartz web project and render a preview. Summarise skipped actors and material warnings. Leave the source unchanged.",
    image:"unreal",report:"city/conversion/",project:".",
    context:"Use a scene.json bundle from schwartz unreal export. For this public demo, five template meshes were rebuilt from Schwartz boxes.",
    calls:[['unreal_convert',{source:'city-export/scene.json',out:'city-web',camera:'CineCameraActor_1',preview:true}]]
},{
    name:"Asset importer",icon:"M12 2L22 7V17L12 22L2 17V7ZM2 7L12 12L22 7M12 12V22",
    title:"Bring a model into a project",
    info:"The original Orbiter GLB contains ten meshes and four texture layers. The importer keeps static transforms and material data. Inspect the result before placing more instances.",
    prompt:"In a new empty bay project, import examples/agent/orbiter.glb as drone and place it as scout at the origin. Inspect four angles and report triangle count, bounds, materials and warnings.",
    image:"side",photo:true,link:"Import guide",report:assetGuide,project:'bay',
    context:"Run from the engine directory. The photo shows the imported model in the finished dock. A new bay starts with a floor and spawn.",
    calls:[['new',{path:'bay',empty:true}],['import',{source:'../examples/agent/orbiter.glb',name:'drone'}],['place',{asset:'drone',name:'scout'}],['inspect',{focus:'scout',angles:4}]]
},{
    name:"Scene editor",icon:"M12 2V22M2 12H22M8 6L12 2L16 6M8 18L12 22L16 18M6 8L2 12L6 16M18 8L22 12L18 16",
    title:"Adjust a named actor",
    info:"Move Orbiter to a new height, capture the same camera and restore its original placement. The actor keeps its materials, geometry and name.",
    prompt:"Check Orbiter starts at [0,0,0] in dock. Raise it 30 cm, inspect the scene camera, then restore its original position. Show me the raised frame and confirm the original transform is back.",
    image:"Reports/Regression/angle-01.png",photo:true,link:"Compare views",report:"Reports/Regression/",context:dock,
    calls:[['move',{name:'orbiter',at:[0,.3,0]}],['inspect',{camera:'scene',width:1440,height:810,out:'raised'}],['move',{name:'orbiter',at:[0,0,0]}]]
},{
    name:"Material generator",icon:"M12 2A10 10 0 1 0 12 22A10 10 0 0 0 12 2M12 2C4 8 4 16 12 22M12 2C20 8 20 16 12 22M2 12H22",
    title:"Turn a colour image into a surface",
    info:"The generator estimates relief from image brightness and packs occlusion, roughness and metallic maps. Inspect a lit sphere to see how highlights reveal the texture.",
    prompt:"In a fresh surface copy of the demo, replace Orbiter with a sphere wearing a rust material from assets/a3.webp. Use 512 px maps, roughness 0.46, metallic 0.66 and strength 5. Show me the result and the generated normal and ORM maps.",
    image:"material",photo:true,link:"Map formats",report:assetGuide+'#generate-a-material-from-a-tileable-image',project:'surface',
    context:"First run python examples/agent/demo.py surface. Rust Coarse 01 by Dimitrios Savva and Rico Cilliers, Poly Haven, CC0.",
    calls:[['remove',{name:'orbiter'}],['material',{source:'../assets/a3.webp',name:'rust',size:512,roughness:.46,metallic:.66,strength:5}],['place',{asset:'sphere',name:'sample',material:'rust',at:[0,1.32,0],scale:[2.24,2.24,2.24]}],['move',{name:'lens',at:[-1.6,2.4,2],color:[1,.8,.55],glow:26}],['inspect',{...frame,out:'rust'}]]
},{
    name:"Asset optimiser",icon:"M4 9H9V4M2 2L9 9M15 4V9H20M22 2L15 9M9 20V15H4M2 22L9 15M20 15H15V20M22 22L15 15",
    title:"Make a lower-detail copy",
    info:"A 50% target reduced this mesh from 59,744 to 51,172 triangles. Open edges and UV seams limited the reduction. Check the actual ratio before swapping models.",
    prompt:"Optimise Orbiter in dock as a separate model named scout-low. Target half the triangles and 256 px textures. Check its wireframe from the authored camera, report the actual ratio, then restore the original model.",
    image:"lod",photo:true,report:"Reports/Wireframe/",link:"Original wireframe",context:dock,
    calls:[['optimise',{asset:'orbiter',name:'scout-low',ratio:.5,size:256}],['move',{name:'orbiter',asset:'scout-low'}],['inspect',{camera:'scene',view:'wireframe',out:'low'}],['move',{name:'orbiter',asset:'orbiter'}]]
},{
    name:"Lighting baker",icon:"M7 12a5 5 0 1 0 10 0a5 5 0 1 0-10 0M12 2V4M12 20V22M2 12H4M20 12H22M5 5L6 6M18 18L19 19M5 19L6 18M18 6L19 5",
    title:"Bake the hangar lighting",
    info:"The baker unwrapped 274 stationary receivers and traced a diffuse bounce. A six-face HDR capture supplies glossy reflections around the drone.",
    prompt:"Bake lightmaps for dock with eight samples and 64 px tiles. Capture a reflection probe at [0,2,2], inspect the scene camera and return the receiver count, probe size and any warnings.",
    image:"lighting",photo:true,report:guide+"tools/agent/lighting_usage.md",link:"Bake guide",context:dock,
    calls:[['lighting_bake',{samples:8,resolution:64,reflections:true,position:[0,2,2],edge:128,reflection_samples:64}],['inspect',{...frame,out:'lit'}]]
},{
    name:"Asset library",icon:"M3 4H8V20H3ZM10 4H14V20H10ZM16 5L20 4L23 19L19 20Z",
    title:"Find a model with its credits",
    info:"Search the catalogue, verify the downloaded GLB against its pinned checksum and import it into a project. The library stores source, credit and licence together.",
    prompt:"In the collection example, replace Orbiter with the CC0 Boom Box. Find it in the library, fetch and verify it, place it on the platform and inspect it. Return the render and original attribution.",
    image:"library",photo:true,report:guide+"tools/agent/library.json",link:"Catalogue",project:'collection',
    context:"First run python examples/agent/demo.py collection. Boom Box by Microsoft, Khronos glTF Sample Assets, CC0.",
    calls:[['remove',{name:'orbiter'}],['library_search',{query:'boom-box'}],['library_fetch',{item:'boom-box'}],['library_use',{item:'boom-box',size:1024}],['place',{asset:'boom-box',at:[0,1.31,0],scale:[114,114,114]}],['inspect',{...frame,out:'picked'}]]
},{
    name:"Project doctor",icon:"M3 5V3H21V21H3V5M2 12H7L10 8L14 16L17 12H22",
    title:"Check a project before building",
    info:"Validate asset references, materials, scene limits and lighting freshness. The doctor assembles the scene and reports missing dependencies without changing the source.",
    prompt:"Run doctor in dock. Summarise asset or configuration problems, stale lighting and missing dependencies. If all checks pass, build the standalone web player and report its file size.",
    diagnostic:true,report:guide+"docs/agents.md",link:"Agent guide",context:dock,
    calls:[['doctor',{}],['build',{web:true}]]
}];

const positional={
    new:"path",import:"source",material:"source",optimise:"asset",move:"name",
    place:"asset",remove:"name",library_search:"query",library_fetch:"item",
    library_use:"item",unreal_convert:"source"
};
let example=examples[0],format='prompt';
function showSnippet(){
    const project=example.project||"dock";
    const calls=example.calls.map(([key,args])=>({
        name:"schwartz_"+key,arguments:key==="new"?args:{project,...args}
    }));
    const cli=example.calls.map(([key,args])=>{
        const words=["schwartz"];
        if(project!=="." && key!=="new")words.push("--project",project);
        words.push(key.replaceAll("_"," "));
        const first=positional[key];
        if(first)words.push(args[first]);
        for(const [k,v] of Object.entries(args)){
            if(k===first)continue;
            words.push("--"+k.replaceAll("_","-"));
            if(v!==true)words.push(String(v));
        }
        return words.join(" ")+" --json";
    });
    $('snippet').textContent=format==="prompt"?example.prompt:format==="cli"?cli.join("\n"):JSON.stringify(calls.length===1?calls[0]:calls,null,2);
    $('snippet').classList.toggle("prompt",format==="prompt");
    $('snippet').scrollTop=0;
    $('context').textContent=(format==="mcp"&&calls.length>1?"Send these tools/call parameters one at a time, in order. ":"")+example.context;
}
for(const button of $('formats').children)button.onclick=()=>{
    format=button.dataset.format;select("formats",button);showSnippet();
};
function showExample(index){
    example=examples[index];
    $('mobile-tool').value=index;
    select('tool-list',$('tool-list').children[index]);
    $('tool-title').textContent=example.title;
    $('tool-info').textContent=example.info;
    const link=$('open-example');
    link.href=example.report;
    link.firstChild.nodeValue=(example.link||"Open report")+" ";
    const output=$("output");
    output.replaceChildren();
    if(example.diagnostic){
        const pre=document.createElement("pre");
        pre.textContent="$ schwartz --project dock doctor --json\n\n"+JSON.stringify({
            ok:true,command:"doctor",passed:true,errors:[],warnings:[],diagnostics:{
                scene:{actors:280,meshes:21,materials:21,texture_layers:4,triangles:64172},
                lighting:"absent"
            }
        },null,2)+"\n\n# Dock report excerpt · dependency versions omitted";
        output.append(pre);
    }else if(example.video){
        const video=document.createElement("video");
        video.src=example.video;video.controls=true;video.playsInline=true;
        video.preload="none";video.poster="media/drone.webp";
        output.append(video);
    }else{
        const open=document.createElement("button"),img=new Image();
        img.src=example.image.endsWith('.png')?example.image:"media/"+example.image+".webp";
        img.alt=example.title+" · Schwartz "+example.name;
        if(example.photo)open.className="fill";
        open.setAttribute("aria-label","Enlarge "+example.name+" screenshot");
        open.onclick=()=>{
            const full=$('zoom').querySelector("img");
            full.alt=img.alt;full.src=img.src;$("zoom").showModal();
        };
        open.append(img);output.append(open);
    }
    showSnippet();
}
for(const [i,item] of examples.entries()){
    const btn=document.createElement("button");
    btn.innerHTML='<svg aria-hidden="true" viewBox="0 0 24 24"><path d="'+item.icon+'"/></svg>';
    btn.append(item.name);
    btn.onclick=()=>showExample(i);
    $("tool-list").append(btn);
    $('mobile-tool').add(new Option(item.name,i));
}
$('mobile-tool').onchange=e=>showExample(+e.target.value);
$('dismiss').onclick=()=>$('zoom').close();
$('zoom').onclick=()=>$('zoom').close();
showExample(0);
let noticeTimer;
for(const btn of document.querySelectorAll('.copy'))btn.onclick=async()=>{
    const source=$(btn.dataset.copy);
    try{
        await navigator.clipboard.writeText(source.textContent);
        $('notice').textContent='Copied to clipboard';
    }catch{
        const range=document.createRange(),selection=window.getSelection();
        range.selectNodeContents(source);selection.removeAllRanges();selection.addRange(range);
        $('notice').textContent='Text selected. Use your copy shortcut.';
    }
    clearTimeout(noticeTimer);
    noticeTimer=setTimeout(()=>$('notice').textContent='',2300);
};
const demos={sector:["Lower Sector","city/dist/index.html"],orbiter:["Orbiter","orbiter.html"],arena:["Relay Arena","arena.html"]};
const player=$("player");
let active;
function launch(key){
    const [title,url]=demos[key];
    active=key;
    $('playing').textContent=title;
    const frame=document.createElement('iframe');
    frame.title=title+' running in Schwartz';
    frame.allow='fullscreen; gamepad';
    frame.onload=()=>frame.focus({preventScroll:true});
    frame.src=url;
    $('screen').replaceChildren(frame);
    $('output').querySelector('video')?.pause();
    if(!player.open)player.showModal();
}
for(const btn of document.querySelectorAll('[data-demo]'))btn.onclick=()=>launch(btn.dataset.demo);
$('next').onclick=()=>{
    const keys=Object.keys(demos);
    launch(keys[(keys.indexOf(active)+1)%keys.length]);
};
$('leave').onclick=()=>player.close();
player.onclose=()=>{$('screen').replaceChildren();};
window.addEventListener('pagehide',()=>{if(player.open)player.close()});
})();
