// Exercise the checked-in CPU ocean ground sampler. No renderer or boat dynamics run.
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const {bed, grid, extra} = JSON.parse(readFileSync(0, "utf8"));
const source = readFileSync(process.argv[2], "utf8");
const init = runInNewContext(source + "\ncreateOcean", {});
const noop = () => {};
const boat = {reset: noop, step: noop, rotation: [0,0,0], velocity: [0,0,0], position: [0,0,0],
    forward: [1,0,0], up: [0,1,0], starboard: [0,0,1], heading: 0};
const e = {actors: [[1,100,0,0,0,0,0,0,0]], settings: [], createBoat: () => boat,
    setLightning: noop, updateSettings: noop, setWeather: noop, setSwell: noop,
    setWake: noop, updateActors: noop};
const ocean = {seaLevel: 10000, timeScale: 1, boat: {points: []}, wake: [[0,0,1],[0,0,-1]],
    weather: [{intensity: 0, stormCloudAmount: 0, fogDensity: 0, cloudCoverage: 0,
        rainIntensity: 0, skyLightIntensity: 0, sunIntensity: 0, fogHeightFalloff: 1}],
    maxRainSpawnRate: 1, ranges: {speed: [1,1], steepness: [0,0]},
    waveA: {steepness: 0}, waveB: {steepness: 0}};
const {ground} = init(e, {ocean, seabed: bed, actors: [{name:"boat", first:0, count:1}],
    oceanActors: {hull:"boat"}, camera: [0,0,0], target: [0,0,0]});
const {x,z,dx,dz,width,depth} = grid;
const result = Buffer.alloc((width*depth + extra.length)*4);
let offset = 0;
for(let j=0;j<depth;j++) for(let i=0;i<width;i++){
    offset = result.writeFloatLE(ground(x+i*dx,z+j*dz),offset);
}
for (const [px, pz] of extra) offset = result.writeFloatLE(ground(px,pz),offset);
process.stdout.write(result);
