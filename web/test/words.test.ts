import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { Finding, Finished } from '../src/engine.ts';
import { money, rules } from '../src/words.ts';

const finding = (must: boolean, kept: boolean): Finding => ({ what: '', clause: '', must, kept, asked: '', found: '', station: null });
const cost = { paving: 1.2e6, earthworks: 3e6, total: 4.2e6 };

test('what could be saved is said only of roads that keep the rules', () => {
    const kept = [finding(true, true), finding(false, false)];
    const usual = money({ cost, proof: { bound: 2.5e6, above: 0.2 }, findings: kept });
    assert.match(usual, /^Paving is \$1\.20 million and earthworks \$3\.00 million\. .* cheaper than \$2\.50 million, .* at most 20\.0 % above the least/);
    const level = money({ cost: { ...cost, earthworks: 20_000 }, proof: { bound: 0, above: null }, findings: kept });
    assert.match(level, /at most \$0\.02 million above the least/);
    // A bound for roads that keep the rules may be far above what this one costs.
    const broken = money({ cost, proof: { bound: 9e9, above: null }, findings: [finding(true, false), ...kept] });
    assert.doesNotMatch(broken, /proven|least|%/);
});

test('advice that is not followed is counted apart from the rules', () => {
    const findings = [finding(true, true), finding(true, false), finding(true, true), finding(false, false), finding(false, true)];
    assert.equal(rules(findings), 'Rules that must hold: 2 of 3 kept. Advice: 1 of 2 followed.');
});

test('the published roads', () => {
    for (const name of ['rattlesnake', 'spirit']) {
        const [road] = JSON.parse(readFileSync(new URL(`../../results/${name}/page.json`, import.meta.url), 'utf8')) as [Finished];
        assert.match(money(road.report), /at most \d+\.\d % above the least/);
        assert.equal(rules(road.report.findings), 'Rules that must hold: 12 of 12 kept. Advice: 0 of 3 followed.');
    }
});
