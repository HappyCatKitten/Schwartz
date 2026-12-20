// Opt-in check of a built startup_fixture.py project. No editor or web server.
'use strict';
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join, resolve} = require('node:path');
const {pathToFileURL} = require('node:url');

const starts = new Map([
    ['/Game/Maps/DriveLab', 'project'],
    ['/Game/Maps/Override', 'map'],
]);

async function play(page, level, drive) {
    // Wait for the selected map and keyboard focus, including after a restart.
    const frame = page.frameLocator('iframe');
    await frame.getByRole('button', {name:'Exit play', exact:true}).waitFor();
    await page.waitForFunction(name => {
        const view = document.querySelector('iframe');
        return view?.title === name && document.activeElement === view;
    }, level.map);
    assert.equal(await page.locator('select').inputValue(), level.id);
    assert.equal(await page.locator('iframe').getAttribute('src'), level.id + '.html?play=1');
    let speed;
    if (drive) {
        const gauge = frame.locator('#gauges strong');
        await frame.locator('#contacts').filter({hasText:'4/4 grounded'}).waitFor();
        await gauge.waitFor();
        await page.keyboard.down('w');
        try {
            await gauge.filter({hasText:/^[1-9]\d*$/}).waitFor();
            speed = Number(await gauge.innerText());
            assert.ok(speed > 0, 'Vehicle did not accelerate in ' + level.map);
        } finally {
            await page.keyboard.up('w');
        }
    }
    await page.keyboard.press('Escape');
    await frame.getByRole('button', {name:'Play', exact:true}).waitFor();
    return {map:level.map, speed_kmh:speed};
}

async function check(folder) {
    const report = JSON.parse(readFileSync(join(folder, 'conversion/report.json'), 'utf8'));
    assert.ok(report.built, 'Convert the fixture with --all-maps and web builds enabled');
    assert.equal(report.failed, 0, 'Check the failed maps in conversion/report.json');
    const levels = report.maps;
    assert.equal(report.entry_map, levels[0].map);
    for (const [name, source] of starts) {
        const level = levels.find(item => item.map === name);
        assert.ok(level, 'Missing fixture map ' + name);
        assert.equal(level.startup?.source, source, name);
        assert.equal(level.startup.status, 'spawned_vehicle', name);
    }

    const course = levels.find(item => item.map === '/Game/VehicleTemplate/Maps/Lvl_VehicleBasic');
    assert.equal(course?.stats.heightfields, 1, 'Expected Landscape collision on the Vehicle Advanced course');
    assert.equal(course?.stats.vehicles, 1, 'Expected a player vehicle on the course');
    const {chromium} = require(process.env.SCHWARTZ_PLAYWRIGHT ||
        require.resolve('playwright', {paths:[resolve(__dirname, '../../tools/agent')]}));
    const args = ['--enable-gpu', '--disable-dev-shm-usage', '--disable-background-networking'];
    if (process.env.SCHWARTZ_GPU === 'software') {
        args.push('--use-angle=swiftshader', '--enable-unsafe-swiftshader');
    } else if (process.platform === 'linux') {
        args.push('--use-angle=vulkan', '--disable-vulkan-surface', '--enable-features=Vulkan',
            '--ignore-gpu-blocklist');
    }
    const browser = await chromium.launch({executablePath:process.env.CHROME_BIN, args});
    const errors = [];
    try {
        const page = await browser.newPage({viewport:{width:960, height:600}, serviceWorkers:'block'});
        page.setDefaultTimeout(30000);
        page.on('pageerror', error => errors.push(error.message));
        page.on('console', message => {
            if (message.type() === 'error') errors.push(message.text().slice(0, 500));
        });
        await page.route(/^https?:/, route => route.abort());
        await page.goto(pathToFileURL(join(folder, 'dist/index.html')).href);
        const menu = page.locator('select');
        assert.deepEqual(await menu.locator('option').allTextContents(), levels.map(item => item.map));
        const played = [];
        for (const level of levels) {
            if (played.length) await menu.selectOption(level.id);
            played.push(await play(page, level, starts.has(level.map) || level === course));
        }
        await page.getByRole('button', {name:'Restart'}).click();
        const restarted = await play(page, levels.at(-1), false);
        assert.deepEqual(errors, []);
        console.log(JSON.stringify({played, restarted:restarted.map}));
    } finally {
        await browser.close();
    }
}

if (process.argv.length !== 3) {
    console.error('Usage: node examples/agent/startup_playtest.cjs PATH_TO_CONVERTED_PROJECT');
    process.exitCode = 2;
} else {
    check(resolve(process.argv[2])).catch(error => {
        console.error(error.message);
        process.exitCode = 1;
    });
}
