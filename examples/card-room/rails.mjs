// The Lightwell exhibit and the HDR error test share the same receivers.
// Positions are defined once in metres. Only the sample grid changes at 3×.
export const railColumns=Array.from({length:20},(_,i)=>80+25*i);
export function installRails(engine,tilted=false){
    const d=tilted?3.595:1.86;
    const pixel=2*d*Math.tan(29*Math.PI/180)/360;
    for(const [i,x] of railColumns.entries()){
        const row=engine.createActor(0,[(x-320)*pixel,1.64,2.14-d-(tilted?.002:.035)]);
        row[2]=4;
        if(tilted)row[7]=x<320?48:-48;
        row.splice(9,10,(tilted?8.15:5.4)*pixel,(222+Math.abs(10-i)*3)*pixel,
            tilted?.004:.07,.9,.9,.9,.8,0,0,-1);
        engine.addActor(row);
    }
    engine.updateActors();
    return pixel;
}
