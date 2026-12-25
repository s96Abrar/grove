// node render.js           renders every frame to frames/ with four pages at once
// node render.js 1.6 4.2   renders single stills to stills/
const {chromium} = require('playwright'), fs = require('fs'), path = require('path');
const FPS = 30, COUNT = 21 * FPS, times = process.argv.slice(2).map(Number);
(async () => {
  const folder = path.join(__dirname, times.length ? 'stills' : 'frames');
  fs.mkdirSync(folder, {recursive: true});
  const browser = await chromium.launch({args: ['--allow-file-access-from-files']});
  const jobs = times.length ? times.map(t => [t, `t${t.toFixed(2)}.png`]) : Array.from({length: COUNT}, (_, i) => [i / FPS, `f${String(i).padStart(4, '0')}.png`]);
  await Promise.all([0, 1, 2, 3].map(async worker => {
    const page = await browser.newPage({viewport: {width: 1920, height: 1080}});
    page.on('pageerror', error => { console.error(error); process.exit(1); });
    await page.goto('file://' + path.join(__dirname, 'video.html'));
    await page.evaluate(() => window.ready);
    for (let i = worker; i < jobs.length; i += 4) {
      await page.evaluate(t => render(t), jobs[i][0]);
      await page.screenshot({path: path.join(folder, jobs[i][1])});
    }
  }));
  await browser.close();
})();
