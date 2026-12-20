// Daylight keeps the authored sun direction and the fifteen imported lights.
// Disable the night-only bounce layer and wet asphalt before GPU upload.
const dayMode=()=>new URLSearchParams(location.search).get("light")==="day";
function prepareTour(engine,meta,pack){
    if(!dayMode())return;
    pack.wetness=0;
    for(const a of pack.instances)a.local=false;
    pack.lightmaps=pack.lightmaps.slice(0,1);
    for(const material of pack.materials)material[7]*=.27;
    for(const decal of pack.decals)for(let i=16;i<19;++i)decal[i]*=.27;
    engine.actors=engine.actors.slice(0,meta.actors+15);
    engine.updateActors();
    meta.notes="Original layout and camera positions. Schwartz renders new daylight using the map’s sun direction and baked sky visibility.";
}
function createTour(engine,meta,compact){
    function options(option){
        // Keep the 32-light budget even when trying a new source in the
        // night scene. Reuse its last distant accent until the test ends.
        const lights=engine.actors;
        option("lamp","Test light","Beside the truck in the first shot.","off",mode=>{
            engine.actors=lights;
            if(mode!=="off"){
                const test=engine.createActor(15,[-9.75,1.3,-7.95]);
                test[2]=4;
                test.splice(12,3,...(mode==="amber"?[1,.53,.12]:[.08,.83,1]));
                test[17]=128;test[27]=8;
                engine.actors=lights.slice(0,meta.actors+31);
                engine.addActor(test);
            }
            engine.updateActors();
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
        Object.assign(engine.settings,{"4":7.96,"6":2.86,"7":0.0017,"12":0.34,"13":1.168,"14":1.174,"15":0.213,"16":0.28,"17":1.3,"18":0.74,"19":0.12,"28":0.56,"29":0.14,"30":0.07,"37":0});
        engine.setWeather({rain:0,wetness:0,clouds:0,mist:0,wind:[0,0]});
        return {shots,step:4,score:"bloom",options};
    }
    // Match the source cameras in camera mode. The tour uses a wider gate.
    Object.assign(engine.settings,{"3":-5.5,"4":0,"6":0.89,"7":0.033,"8":26,"12":0.83,"13":1.142,"14":1.025,"15":0.33,"16":0.51,"17":1.3,"18":1.08,"19":0.12,"28":0.46,"29":0.29,"35":11,"36":1.24,"37":0.31});
    engine.setWeather({rain:.39,wetness:0,clouds:.075,mist:.48,wind:[1.32,.56]});
    return {shots,step:4,score:"rain",options};
}
