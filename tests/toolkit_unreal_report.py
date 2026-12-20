"""Synthetic conversion reports. SCHWARTZ_TEST_BROWSER=1 enables Chromium checks."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from PIL import Image

ENGINE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ENGINE))

from tools.agent.unreal_report import report_page


def example():
    return {
        "project": "Example Station",
        "level": "/Game/Maps/Concourse",
        "engine": "Unreal Engine 5",
        "preview": True,
        "built": True,
        "stats": dict(
            actors=24,
            meshes=4,
            triangles=12800,
            materials=8,
            lights=1,
            cameras=0,
            spawns=0,
            skipped=6,
        ),
        "unsupported": {"DecalActor": 5, "NiagaraActor": 1},
        "warnings": ["Material fallback for rail"] + [f"Warning {i}" for i in range(1000)],
        "actors": [
            dict(
                name=f"beam-{i}",
                label=f"Roof beam {i}",
                cls="StaticMeshActor",
                asset="sm_truss",
                at=[i, 1.5, 0],
            )
            for i in range(23)
        ]
        + [dict(name="light", label="Entrance", cls="PointLight", asset="light", at=[0, 3, 5])],
    }


class ReportTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.directory = Path(tmp.name).resolve()
        self.report = example()

    def generate(self):
        report_page(self.directory, self.report)
        return (self.directory / "index.html").read_text(encoding="utf-8")

    def test_ocean_summary(self):
        self.report["stats"].update(waves=2, weather_presets=6, buoyancy_points=6)
        markup = self.generate()
        self.assertIn("OceanResearch · Schwartz simulation", markup)
        self.assertIn("Wave trains</dt><dd>2", markup)
        self.assertIn("Weather presets</dt><dd>6", markup)
        self.assertIn("Buoyancy points</dt><dd>6", markup)
        self.assertIn("Check water height", markup)
        self.assertNotIn("outside this static conversion", markup)

    def test_links_and_plain_surfaces(self):
        Image.new("RGB", (160, 90), "#135786").save(self.directory / "preview.png")
        markup = self.generate()
        self.assertIn('href="../dist/index.html"', markup)
        self.assertIn('src="preview.png"', markup)
        self.assertIn('href="report.json"', markup)
        self.assertIn("Partial conversion", markup)
        self.assertIn("plain surfaces", markup)
        self.assertIn("12,800", markup)
        self.assertFalse((self.directory / "report.json").exists())
        self.report.update(preview=False, built=False)
        markup = self.generate()
        self.assertNotIn("preview.png", markup)
        self.assertNotIn("../dist/", markup)

    def test_without_preview_or_actors(self):
        self.report.update(actors=[], warnings=[], unsupported={}, stats={"actors": 0})
        markup = self.generate()
        self.assertIn("No actors imported", markup)
        self.assertNotIn("preview.png", markup)

    def test_embedded_data_is_inert(self):
        payload = '</script><img src="bad" onerror="alert(1)">'
        self.report["project"] = self.report["engine"] = self.report["level"] = payload
        self.report["actors"][0]["label"] = payload
        self.report["unsupported"][payload] = 123
        self.report["warnings"].append(payload)
        markup = self.generate()
        self.assertNotIn(payload, markup)
        data = json.loads(markup.split('id="data">', 1)[1].split("</script>", 1)[0])
        self.assertEqual(data["warnings"][-1], payload)
        self.assertEqual(data["classes"][0], [payload, 123])
        self.assertEqual(data["actors"], self.report["actors"])

    @unittest.skipUnless(
        os.environ.get("SCHWARTZ_TEST_BROWSER") == "1", "Set SCHWARTZ_TEST_BROWSER=1"
    )
    def test_search_filter_and_pagination(self):
        Image.new("RGB", (160, 90), "#135786").save(self.directory / "preview.png")
        self.generate()
        page = (self.directory / "index.html").as_uri()
        subprocess.run(
            ["node", "-e", BROWSER, page], cwd=ENGINE / "tools/agent", check=True, timeout=60
        )


BROWSER = """
const assert=require('node:assert/strict');
const {chromium}=require('playwright');
(async()=>{
    const browser=await chromium.launch({executablePath:process.env.CHROME_BIN || undefined});
    try{
        const page=await browser.newPage({viewport:{width:1440,height:830},offline:true});
        const errors=[];
        page.on('pageerror',err=>errors.push(err.message));
        await page.goto(process.argv[1]);
        const rows=page.locator('tbody tr');
        assert.equal(await rows.count(),20);
        await page.click('#next');
        assert.equal(await rows.count(),4);
        await page.selectOption('#kind','PointLight');
        assert.equal(await rows.count(),1);
        assert.match(await rows.innerText(),/Entrance/);
        await page.selectOption('#kind','');
        await page.fill('#search','Truss');
        assert.equal(await rows.count(),20);
        await page.fill('#search','beam-12');
        assert.equal(await rows.count(),1);
        await page.click('[data-key="classes"]');
        assert.equal(await rows.count(),2);
        assert.match(await rows.first().innerText(),/DecalActor/);
        await page.click('[data-key="warnings"]');
        await page.fill('#search','fallback');
        assert.equal(await rows.count(),1);
        await page.fill('#search','none found');
        assert(await page.isVisible('#empty'));
        await page.setViewportSize({width:375,height:720});
        await page.click('[data-key="actors"]');
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
        assert.deepEqual(errors,[]);
    }finally{
        await browser.close();
    }
})().catch(err=>{console.error(err);process.exitCode=1;});
"""


if __name__ == "__main__":
    unittest.main()
