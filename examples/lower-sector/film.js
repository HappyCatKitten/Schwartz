// Daylight keeps the authored sun direction and the fifteen imported lights.
// Disable the night-only bounce layer and wet asphalt before GPU upload.
const dayMode=()=>new URLSearchParams(location.search).get("light")==="day";
const daylight={power:16.5,warmth:0};
function prepareTour(engine,meta,pack){
    if(!dayMode())return;
    pack.wetness=0;
    engine.setIllumination({sky:meta.skyTint,sun:meta.solarTint});
    for(const a of pack.instances)a.local=false;
    pack.lightmaps=pack.lightmaps.slice(0,1);
    // Keep the relative intensities of self-lit signs and the sun when
    // changing from source scene units to Schwartz scene-linear light.
    // Match the warm solar tint in src/render.rs.
    const sunY=daylight.power*(1-daylight.warmth*(.7152*.286+.0722*.559));
    const units=meta.sourceSunIlluminance*meta.emissionGain;
    const gain=units>0?Math.min(64,sunY/units):1;
    if(meta.surfaceCache)meta.surfaceCache.emission=gain;
    for(const material of pack.materials)material[7]*=gain;
    // Signs are projected directly onto lit metal. Keep the thin strokes
    // readable where the source image combines emission with coverage.
    for(const decal of pack.decals)for(let i=16;i<19;++i)decal[i]*=gain*.26;
    engine.actors=engine.actors.slice(0,meta.actors+meta.importedLights);
    const scale=meta.lightGain>0&&meta.sourceSunIlluminance>0?
        sunY/(meta.lightGain*meta.sourceSunIlluminance):1;
    for(const light of engine.actors.slice(meta.actors)){
        const power=light[17]*scale;
        // The serialized intensity field tops out at 250. Split the
        // remainder into the squared colour term before uploading.
        if(power>250)for(let k=12;k<=14;++k)light[k]*=Math.sqrt(power/250);
        light[17]=Math.min(250,power);
    }
    engine.updateActors();
    meta.notes="Original layout and camera positions. Schwartz renders new daylight using the map’s sun direction and baked sky visibility.";
}
function createTour(engine,meta,compact){
    function options(option){
        let panels=true,shadows=true;
        option("panels","Rectangular lights","Switch the nine panels to wide spotlights.",panels,on=>{
            panels=on;engine.setRectLights(panels,shadows);
        });
        option("panel-shadows","Soft shadows","Cast shadows from the light panels.",shadows,on=>{
            shadows=on;engine.setRectLights(panels,shadows);
        });
        // Rebuild both toggles from the same immutable actor list. The
        // original pane records restore the full opaque material and flags.
        const scene=engine.actors;
        const opaque=new Map((meta.glassFallback||[]).map(row=>[row[0],row]));
        let glass=true,lamp="off";
        function refreshActors(){
            engine.actors=glass?scene.slice():scene.map(row=>opaque.get(row[0])??row);
            // The work lamp is a new source. Don't delete a distant fixture
            // to make room for it. Constrained devices still rank the list.
            engine.setTiledLights?.(lamp!=="off");
            if(lamp!=="off"){
                const test=engine.createActor(15,[-9.75,1.3,-7.95]);
                test[2]=4|2048; // No shadow. This movable light is absent from the night bake.
                test.splice(12,3,...(lamp==="amber"?[1,.53,.12]:[.08,.83,1]));
                test[17]=128;test[27]=8;
                engine.addActor(test);
            }
            engine.updateActors();
        }
        if(opaque.size)option("glass","Glass","See through the six apartment windows.",glass,on=>{
            glass=on;refreshActors();
        });
        option("lamp","Test light","Beside the truck in the first shot.",lamp,mode=>{
            lamp=mode;refreshActors();
        },{off:"Off",amber:"Amber",cyan:"Cyan"});
    }
    const shots=[
        [[-13,0.48,-16.55],[-14.99,1.08,-13.68],[-6.58,4.27,3.8],[-7.54,4.05,5.63],42,37,1.2,12.5,9.5],
        [[-3.3,1.85,3.07],[-2.8,2.2,1.71],[1.37,4.27,-0.28],[1.34,4.43,0.47],36,31,2.9,6.53,4.82],
        [[-10.5,10.43,18.05],[-8.23,7.77,14.65],[1.38,4.96,0.89],[0.72,4.38,0.26],36,34,2,18.5,16.9],
        [[-7.67,2.38,-7.42],[-8.85,2.72,-6.84],[-11.47,2.22,-4.55],[-11.45,2.43,-4.68],28,32,5,4.6,3.5],
        [[-6.81,0.5,-8.4],[-5.58,1.02,-4.9],[0.32,2.91,2.16],[0.73,3.63,3.28],43,42,1.4,11.9,9.7],
        [[-6.2,0.73,29.89],[-8.75,1.14,27.28],[-1.28,5.3,6.44],[1.06,5.85,6.14],34,39,2.3,8.52,6.9],
        [[-14.7,0.48,-8.81],[-15.98,1.35,-7.92],[-10.18,2.45,-1.23],[-10.37,2.35,-0.61],45,39,1.8,6.4,6.75],
        [[-7.68,0.74,-12.24],[-10.19,0.44,-16.13],[-3.86,3.72,4.4],[-4.67,3.95,4.14],37,41,1.75,15,19.5]
    ];
    if(dayMode()){
        Object.assign(engine.settings,{"4":daylight.power,"6":1.78,"7":0.0017,"12":0.49,"13":1.26,"14":1.29,"15":0.142,"16":0.26,"17":1.37,"18":0.96,"19":0.12,"28":0.53,"29":daylight.warmth,"30":0.07,"37":0});
        engine.setWeather({rain:0,wetness:0,clouds:0,mist:0,wind:[0,0]});
        return {shots,step:4,score:"bloom",options,
            exposure:{key:.125,minEV:-.85,maxEV:1.55,strength:.46,grade:.78,warmth:-.1,tint:.075,toe:-.14,
                shadows:[-.42,-.34,1.3],midtones:[-.21,.01,.64],highlights:[.07,.06,-.06]}};
    }
    // Match the source cameras in camera mode. The tour uses a wider gate.
    Object.assign(engine.settings,{"3":-5.5,"4":0,"6":0.89,"7":0.033,"8":26,"12":0.83,"13":1.142,"14":1.12,"15":0.33,"16":0.51,"17":1.3,"18":1.08,"19":0.12,"28":0.46,"29":0.29,"35":11,"36":1.24,"37":0.31});
    engine.setWeather({rain:.39,wetness:0,clouds:.075,mist:.48,wind:[1.32,.56]});
    return {shots,step:4,score:"rain",options,
        exposure:{key:.045,minEV:-.62,maxEV:1.28,strength:.65,grade:.82,warmth:-.08,tint:.04,toe:.09,
            shadows:[-.06,.02,.15],highlights:[.12,.025,-.03]}};
}
