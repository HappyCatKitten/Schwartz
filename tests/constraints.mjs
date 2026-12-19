// node tests/constraints.mjs /path/to/constraints.mjs
import assert from "node:assert/strict";
import {pathToFileURL} from "node:url";
const { PhysicsWorld } = await import(pathToFileURL(process.argv[2]));
const world = await PhysicsWorld.create();
try {
    const chassis=world.addBox({position:[0,1.5,0],halfExtents:[.92,.28,2.1],mass:1200});
    const car=world.addVehicle(chassis);
    assert.throws(()=>world.addVehicle(chassis), /chassis/);
    assert.throws(()=>world.addVehicle(chassis,{mount:3}), /Unknown field/);
    assert.throws(()=>world.drive(car,{steer:1.2}), /steer/);
    assert.throws(()=>world.snapshot(), /unconstrained/);
    assert.throws(()=>world.fork(), /unconstrained/);
    world.step(360);
    const ride=world.vehicle(car);
    assert.equal(ride.body,chassis);
    assert.equal(ride.wheels.length,4);
    for(const w of ride.wheels) {
        assert(Math.abs(w.load-2943)<1);
        assert(Math.abs(w.center[1]-.33)<1e-4);
        assert.equal(w.contact.body,0);
        assert.deepEqual(w.contact.normal,[0,1,0]);
        assert(Math.abs(Math.hypot(...w.rotation)-1)<1e-5);
    }
    const ray=[[0,4,0],[0,-2,0],5];
    assert.equal(world.castRay(...ray).body,chassis);
    assert.equal(world.castRay(...ray,chassis).distance,4);
    assert.equal(world.castRay([2,4,0],[0,-1,0],5,0),null);
    assert.throws(()=>world.castRay([0,2,0],[0,0,0],10), /nonzero/);
    world.drive(car,{throttle:1});
    world.step(260);
    const speed = world.vehicle(car).speed;
    assert(speed>19 && world.body(chassis).position[2]<-28);
    world.drive(car,{steer:.25});
    world.step(18);
    const turns=world.vehicle(car).wheels;
    assert.notEqual(turns[0].steer,turns[1].steer);
    assert(turns[1].spin > 10);
    world.drive(car,{brake:1});
    world.step(360);
    assert(Math.abs(world.vehicle(car).speed)<.02);
    world.drive(car,{throttle:-.75});
    world.step(120);
    assert(world.vehicle(car).speed< -6);
    assert(world.removeVehicle(car));
    assert(!world.removeVehicle(car));
    assert.throws(()=>world.vehicle(car), /Unknown/);
    world.clear();

    const weight=world.addSphere({position:[0,2,0],radius:.12,mass:6});
    const a={body:weight}, b={local:[0,3,0]};
    for(const kind of ["ball","distance","hinge","weld"]) {
        const id=world.addJoint({kind,a,b,length:1});
        assert(!world.joint(id).broken);
        assert(world.removeJoint(id));
    }
    const joint=world.addJoint({kind:"rope",a,b,length:1,breakImpulse:2});
    const calm=world.step(30);
    assert.equal(calm.breaks.length,0);
    world.applyImpulse(weight,[0,-25,0]);
    const impact=world.step(20);
    assert.equal(impact.breaks.length,1);
    const event=impact.breaks[0];
    assert.equal(event.joint,joint);
    assert(event.tick>30 && event.tick<=50 && event.point.every(Number.isFinite));
    assert(world.joint(joint).broken);
    assert(!world.repairJoint(joint).broken);
    assert(world.removeJoint(joint));
    assert(!world.removeJoint(joint));
    assert.throws(()=>world.repairJoint(joint), /Unknown/);

    const origin=[1,4,0];
    const grid={origin,columnStep:[.1,0,0],rowStep:[0,0,.1],columns:41,rows:30};
    assert.throws(()=>world.addCloth({...grid,rows:2000}),/Invalid/);
    const sheet=world.addCloth(grid);
    world.pinCloth(sheet,0,{local:origin});
    world.pinCloth(sheet,40,{local:[5,4,0]});
    world.setClothWind(sheet,[0,0,1.5]);
    world.impulseCloth(sheet,1128,[0,-.015,0]);
    world.step(45);
    const cloth=world.cloth(sheet);
    assert.equal(cloth.positions.length,41*30*3);
    assert.deepEqual(Array.from(cloth.positions.slice(0,3)),origin);
    assert(cloth.positions.at(-2)<3.8);
    assert(cloth.normals.every(Number.isFinite));
    assert.equal(cloth.indices.length,40*29*6);
    assert.equal(Math.max(...cloth.indices),41*30-1);
    world.unpinCloth(sheet,0);
    world.step(12);
    assert(world.cloth(sheet).positions[1] <4);
    assert(world.removeCloth(sheet));
    assert.throws(()=>world.cloth(sheet), /Unknown/);
    const saved=world.snapshot();
    world.restore(saved);
    assert.deepEqual(world.snapshot(),saved);
    console.log(JSON.stringify({speed,loads:ride.wheels.map(w=>w.load),event,
        clothPoints:cloth.positions.length/3,maxStrain:cloth.maxStrain}));
} finally { world.dispose(); }
assert.throws(()=>world.vehicle(1), /disposed/);
