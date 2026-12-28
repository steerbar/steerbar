import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import path from 'node:path'

const { chromium } = await import(process.env.STEERBAR_PLAYWRIGHT ?? 'playwright')
const pageURL = new URL('../diseno/expresiones.html', import.meta.url).href
for (const width of [1440, 1024, 390, 320]) {
  test('las expresiones funcionan sin conexión a ' + width + ' px', async t => {
    const browser = await chromium.launch()
    t.after(() => browser.close())
    const p = await browser.newPage({ viewport: { width, height: width < 500 ? 844 : 920 }, reducedMotion: width === 320 ? 'reduce' : 'no-preference', offline: true })
    p.setDefaultTimeout(4500)
    const errors = []
    p.on('pageerror', e => errors.push(e.message))
    p.on('console', e => { if (e.type() === 'error') errors.push(e.text()) })
    await p.goto(pageURL)
    assert.deepEqual(errors, [])
    const id = s => p.locator('#' + s)
    assert.equal(await p.locator('.state').count(), 10)
    if (process.env.FOTOS) await p.screenshot({path:path.join(process.env.FOTOS, 'expresiones-' + width + '.png'), fullPage:true})
    assert.equal(await p.evaluate(() => document.documentElement.scrollWidth), width)
    if (width === 320) assert.equal(await id('toggle').getAttribute('aria-label'), 'Reproducir')
    const change = (k,v) => id(k).evaluate((el,n) => { el.value = n; el.dispatchEvent(new Event('input')) }, v)
    await p.locator('[data-view=mark]').click()
    const art = () => p.locator('#art rect').evaluateAll(rects => rects.map(el => ['x','y','width','height','rx'].map(k => Number(el.getAttribute(k)))))
    const mark = [[4,10,34,17,8.5],[62,10,34,17,8.5],[46,34,34,17,8.5]]
    assert.deepEqual(await art(),mark)
    await p.locator('[data-view=now]').click()
    assert.equal(await id('current').isVisible(), true)
    await p.locator('[data-view=new]').click()
    await id('guide').check()
    assert.equal(await id('lines').isVisible(),true)
    await change('time',0)
    const buttons = await p.locator('.state').all()
    for (const b of buttons) {
      await b.click()
      await change('time', 0)
      assert.deepEqual(await art(), mark)
      await change('time', 1000)
      assert.deepEqual(await art(), mark)
      const poses = await p.evaluate(() => {
        const input = document.getElementById('time')
        return Array.from({length: 50},(_,i) => {
          input.value=i*20
          input.dispatchEvent(new Event('input'))
          return document.getElementById('art').innerHTML
        })
      })
      assert.ok(new Set(poses).size >= 5)
    }
    await id('state-permission').click()
    await change('time', 300)
    await change('amp',70)
    await change('ms',1650)
    await change('lag',40)
    await id('light').uncheck()
    const mouth = p.locator('#art rect').last()
    await mouth.scrollIntoViewIfNeeded()
    const before = await art()
    const b = await mouth.boundingBox()
    await p.mouse.move(b.x+b.width/2,b.y+b.height/2)
    await p.mouse.down()
    await p.mouse.move(b.x+b.width/2-8,b.y+b.height/2+2,{steps:4})
    await p.mouse.up()
    assert.ok((await art())[2][0]<before[2][0])
    const download = async button => {
      const [f] = await Promise.all([p.waitForEvent('download'), id(button).click()])
      return readFile(await f.path(), 'utf8')
    }
    const svg = await download('svgExport')
    const valid = await p.evaluate(xml => {
      const doc = new DOMParser().parseFromString(xml,'image/svg+xml')
      return !doc.querySelector('parsererror') && doc.querySelectorAll('rect').length===3 && !!doc.querySelector('animate[dur="1650ms"]')
    },svg)
    assert.equal(valid,true)
    const json = await download('save')
    assert.equal(JSON.parse(json).gestures[4].amp,70)
    await p.reload()
    await id('state-permission').click()
    assert.equal(await id('amp').inputValue(), '70')
    await id('resetOne').click()
    assert.equal(await id('amp').inputValue(),'100')
    await id('inputFile').setInputFiles({name:'prueba.json',mimeType:'application/json',buffer:Buffer.from(json)})
    await p.waitForFunction(()=>document.getElementById('amp').value==='70')
    await id('inputFile').setInputFiles({name:'error.json',mimeType:'application/json',buffer:Buffer.from('{}')})
    await p.waitForFunction(()=>document.getElementById('status').textContent.includes('No se pudo'))
    assert.equal(await id('amp').inputValue(),'70')
    assert.deepEqual(errors,[])
  })
}
