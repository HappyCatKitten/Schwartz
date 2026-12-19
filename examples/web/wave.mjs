// A row of pivots on one horizontal axle. Reuse the actor IDs on every frame.
export function waveMachine(scene) {
    const ink = {color:[0.075,0.14,0.17], roughness:0.39, metal:0.35};
    const brass = {color:[1,0.65,0.28], roughness:0.26, metal:0.8};
    const steel = {color:[0.72,0.81,0.86], roughness:0.32, metal:0.75};
    const height = 1.77, arm = 1.33;
    const rods = scene.batch(({add}) => {
        function part(kind, material, position, size, rotation) {
            return add(kind, {material, position, size, rotation, body:"ghost"});
        }
        part("box", {color:[0.9,0.91,0.89], roughness:1}, [0,0,0], [500,0.04,500], [0,0,0]);
        part("box", ink, [0,0.18,0], [8.36,0.27,3.04], [0,0,0]);
        part("box", brass, [0,0.14,0], [8.38,0.023,3.06], [0,0,0]);
        part("cylinder", steel, [0,height,0], [0.13,7.88,0.13], [0,0,90]);
        for (const x of [-3.76,3.76]) {
            for (const side of [-1,1])
                part("box", ink, [x,1.04,side*0.38], [0.22,1.68,0.21], [-side*27,0,0]);
            part("cylinder", brass, [x,height,0], [0.5,0.26,0.5], [0,0,90]);
            part("cylinder", ink, [x,height,0], [0.33,0.29,0.33], [0,0,90]);
        }
        return Array.from({length:19}, (_,i) => {
            const x = (i-9)*0.36, origin = [x,height,0];
            part("cylinder", brass, origin, [0.23,0.24,0.23], [0,0,90]);
            const rod = part("cylinder", steel, origin, [0.057,arm*2,0.057], [90,0,0]);
            const bead = color => part("sphere", {color, roughness:0.22, metal:0.19}, origin,
                [0.32,0.32,0.32], [0,0,0]);
            return {x,rod, front:bead([0.03,0.43+i*0.02,0.52+i*0.014]), back:bead([1,0.33+i*0.022,0.08])};
        });
    });

    return (time, waves) => scene.batch(({set}) => {
        rods.forEach(({x,rod,front,back},i) => {
            const angle = 1.1 * Math.sin(i/(rods.length-1)*waves*2*Math.PI - time*2);
            const y = arm*Math.sin(angle), z = arm*Math.cos(angle);
            set(rod, {rotation:[90 + angle*180/Math.PI,0,0]});
            set(front, {position:[x,height-y,z]});
            set(back, {position:[x,height+y,-z]});
        });
    });
}
