// Run with Node and playwright-core on NODE_PATH; uses the locally installed Chrome.
const assert = require('node:assert/strict');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { chromium } = require('playwright-core');

const examples = [
  ['energy', 'eV', 'J', '1', '1,602176634 × 10⁻¹⁹ J'],
  ['molarEnergy', 'eV/hạt', 'kJ/mol', '1', '96,48533212 kJ/mol'],
  ['mass', 'kg', 'mg', '1', '1000000 mg'],
  ['volume', 'cm³', 'mL', '250', '250 mL'],
  ['temp', 'F', 'C', '32', '0 °C'],
  ['pressure', 'atm', 'kPa', '1', '101,325 kPa'],
  ['amount', 'mol', 'hạt', '1', '6,02214076 × 10²³ hạt'],
  ['molarity', 'mol/m³', 'mmol/L', '1', '1 mmol/L'],
  ['massconc', 'mg/mL', 'g/L', '1', '1 g/L'],
  ['density', 'g/cm³', 'kg/m³', '1', '1000 kg/m³'],
  ['fraction', '% (m/m)', 'ppm (m/m)', '1', '10000 ppm (m/m)'],
  ['length', 'Å', 'nm', '10', '1 nm'],
  ['time', 'h', 's', '1,5', '5400 s'],
  ['freq', 'GHz', 'MHz', '2', '2000 MHz'],
  ['molarMass', 'kg/kmol', 'g/mol', '18', '18 g/mol'],
  ['flow', 'mL/min', 'L/h', '100', '6 L/h'],
  ['charge', 'mAh', 'C', '1', '3,6 C'],
  ['current', 'mA', 'A', '350', '0,35 A'],
  ['power', 'W', 'kW', '1000', '1 kW'],
  ['molality', 'mmol/g', 'mol/kg', '2', '2 mol/kg'],
  ['molVolume', 'm³/kmol', 'L/mol', '22,4', '22,4 L/mol'],
  ['area', 'cm²', 'm²', '10000', '1 m²'],
  ['heatCapacity', 'J/(g·K)', 'J/(kg·K)', '4,18', '4180 J/(kg·K)'],
  ['molHeat', 'cal/(mol·K)', 'J/(mol·K)', '1', '4,184 J/(mol·K)'],
  ['rate', 'mol/(L·s)', 'mmol/(L·min)', '1', '60000 mmol/(L·min)'],
  ['conductivity', 'mS/cm', 'S/m', '2,5', '0,25 S/m'],
  ['potential', 'mV', 'V', '125', '0,125 V'],
  ['wavenumber', 'cm⁻¹', 'm⁻¹', '1600', '160000 m⁻¹'],
];

async function check() {
  const browser = await chromium.launch({channel: 'chrome'});
  try {
    const page = await browser.newPage({reducedMotion: 'reduce'});
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(pathToFileURL(path.join(__dirname, '../ui/Notch.html')).href);
    await page.locator('#idleTrigger').click();
    for (const [group, from, to, input, expected] of examples) {
      await page.selectOption('#chemGroup', group);
      await page.selectOption('#fromUnit', from);
      await page.selectOption('#toUnit', to);
      await page.fill('#chemInput', input);
      assert.equal(await page.textContent('#chemResult'), expected, group);
      assert.equal(await page.textContent('#chemError'), '', group);
    }
    assert.equal(await page.locator('#chemGroup option').count(), examples.length);
    await page.locator('[data-preset="energy|J|eV|1"]').click();
    await page.locator('#btnSwapUnits').click();
    await page.waitForFunction(() => document.getElementById('chemResult').textContent === '1 J');
    for (const invalid of ['1e999', '1e-999', '2,3,4', '1 2']) {
      await page.fill('#chemInput', invalid);
      assert.ok(await page.textContent('#chemError'), invalid);
    }
    await page.selectOption('#chemGroup', 'temp');
    await page.fill('#chemInput', '-273.16');
    assert.ok(await page.textContent('#chemError'));
    assert.deepEqual(errors, []);
    console.log('Verified all ' + examples.length + ' quantities, reverse conversion and invalid inputs.');
  } finally {
    await browser.close();
  }
}

check().catch(error => { console.error(error); process.exitCode = 1; });