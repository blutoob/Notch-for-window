// Run with playwright-core available on NODE_PATH and CHROME pointing at Chromium.
const {chromium} = require('playwright-core');
const assert = require('node:assert/strict');
const {pathToFileURL} = require('node:url');
const path = require('node:path');

(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME});
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.addInitScript(() => {
      window.sample = {id:1, source:'Test', title:'Fixture', artist:'Tester', album:'Test album',
        playing:false, duration:25, position:0, updated:Date.now(), rate:1, seek:true, play:true, pause:true};
      window.publish = changes => {
        Object.assign(sample, changes);
        window.dispatchEvent(new CustomEvent('notch-native', {detail:{kind:'media', data:[sample]}}));
      };
      window.ipc = {postMessage(raw) {
        if (raw.startsWith('{')) {
          const msg = JSON.parse(raw);
          if (msg.action === 'control' && msg.command.seek) sample.position = msg.command.seek.ticks / 1e7;
          if (['media','control'].includes(msg.action)) queueMicrotask(() => publish({}));
        }
      }};
    });
    let requests = 0;
    await page.route('https://lrclib.net/api/**', async route => {
      const url = new URL(route.request().url());
      requests++;
      const name = url.searchParams.get('track_name');
      if (name === 'Offline') return route.abort();
      const record = name === 'Fixture' ? {syncedLyrics:'[00:00.00]First\n[00:01.00]Second\n[00:10.00]Third <safe>\n[00:15.00]' + 'Long line '.repeat(20) + '\n[00:23.00]Last'}
        : name === 'Timed words' ? {hasWordSync:true, syncedLyrics:'[00:00.00]First second', lyricsfile:
          'lines:\n  - start_ms: 0\n    end_ms: 8000\n    words:\n      - {text: "First ", start_ms: 0, end_ms: 1000}\n      - {text: second, start_ms: 4000, end_ms: 8000}'}
        : name === 'Instrumental' ? {instrumental:true} : name === 'Plain' ? {plainLyrics:'Plain'} : null;
      await route.fulfill({status:record || url.pathname.endsWith('search') ? 200 : 404,
        json:url.pathname.endsWith('search') ? [] : record,headers:{'access-control-allow-origin':'*'}});
    });
    await page.goto(pathToFileURL(path.resolve(__dirname,'../ui/Notch.html')).href);
    assert.equal(await page.evaluate(() => parseLrc('[offset:100]\n[00:01.20][00:02.300]x')[1].at), 2.1999999999999997);
    assert.deepEqual(await page.evaluate(() => parseLrc('[00:03.1]Time [04:00] stays in the line')), [{at:3.1,text:'Time [04:00] stays in the line'}]);
    const active = text => page.waitForFunction(s => document.querySelector('#lyricsBox .active')?.textContent === s, text, {timeout:5000});
    assert.equal(await page.locator('#idleLyricWrap').isVisible(), false);
    assert.equal(requests, 0);
    await page.evaluate(() => {idleTrigger.click(); document.querySelectorAll('.launcher-tile')[9].click();});
    await active('First');
    await page.evaluate(() => publish({playing:true,updated:Date.now()}));
    await active('Second');
    assert.equal(await page.locator('#idleLyricText').textContent(), 'Second');
    await page.evaluate(() => publish({playing:false, position:0.6, updated:Date.now()}));
    await active('First');
    await page.waitForTimeout(1250);
    assert.equal(await page.locator('#lyricsBox .active').textContent(),'First');
    const fill = selector => page.locator(selector).evaluateAll(spans => spans.map(s => parseFloat(s.style.getPropertyValue('--sung'))));
    const mediaFill = '#lyricsBox .active .sung-part';
    assert.deepEqual(await fill(mediaFill), [60]);
    await page.evaluate(() => publish({title:'Timed words',position:2}));
    await active('First second');
    assert.deepEqual(await fill(mediaFill), [100,0]);
    await page.evaluate(() => publish({position:6}));
    assert.deepEqual(await fill(mediaFill), [100,50]);
    await page.evaluate(() => publish({playing:true,position:6,updated:Date.now()}));
    await page.waitForFunction(() => parseFloat(lyricsBox.querySelector('.active .sung-part:last-child').style.getPropertyValue('--sung')) > 53);
    await page.evaluate(() => publish({playing:false,position:0.25}));
    assert.deepEqual(await fill(mediaFill), [25,0]);
    await page.waitForTimeout(180);
    assert.deepEqual(await fill(mediaFill), [25,0]);
    await page.evaluate(() => publish({title:'Fixture',position:0.6}));
    await active('First');
    await page.evaluate(() => btnLyricPlus.click());
    await active('Second');
    await page.evaluate(() => {btnMediaFullLyrics.click(); fullLyricsSeek.value=50; fullLyricsSeek.dispatchEvent(new Event('change'));});
    await active('Third <safe>');
    assert.equal(await page.locator('#fullLyricsStage .is-active').textContent(), 'Third <safe>');
    assert.deepEqual(await fill('#fullLyricsStage .is-active .sung-part'), await fill(mediaFill));
    await page.evaluate(() => btnFullIdleLyrics.click());
    await page.evaluate(() => btnFullLyricsCollapse.click());
    assert.equal(await page.locator('#idleLyricText').textContent(), 'Third <safe>');
    assert.equal(await page.locator('#idleLyricWrap').isVisible(), true);
    for (const [name, msg] of [['Instrumental','không lời'],['Plain','chưa có mốc'],['Unknown','Chưa tìm thấy'],['Offline','Không tải được']]) {
      await page.evaluate(title => publish({title}), name);
      await page.waitForFunction(msg => lyricsBox.textContent.includes(msg), msg);
    }
    const before = requests;
    await page.evaluate(() => publish({title:'Fixture'}));
    await active('Third <safe>');
    assert.equal(requests, before);
    await page.evaluate(() => publish({duration:0}));
    assert.match(await page.locator('#lyricsBox').textContent(),/vị trí/);
    await page.evaluate(() => setIdleLyrics.click());
    await page.reload();
    assert.equal(await page.locator('#btnIdleLyricsToggle').getAttribute('aria-pressed'), 'false');
    assert.equal(await page.locator('#idleLyricWrap').isVisible(), false);
    await page.evaluate(() => setIdleLyrics.click());
    await active('First');
    assert.deepEqual(errors, []);
    console.log('Passed timed lines, pause, seek, offset, full and compact views, cache and unavailable lyrics.');
  } finally {await browser.close();}
})().catch(e => {console.error(e); process.exitCode = 1;});
