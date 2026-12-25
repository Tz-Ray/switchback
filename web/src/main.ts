import engine from 'virtual:engine';
import sites from 'virtual:sites';
import licences from '../THIRD-PARTY.txt?raw';
import { Drive } from './drive.ts';
import { Crew, type Curve, type Finished, type Line, type News, type Today } from './engine.ts';
import { GroundMap, type About, type Place } from './map.ts';
import { project, type V3 } from './math.ts';
import { Orbit, pick } from './orbit.ts';
import { Drawing } from './profile.ts';
import { View, type Camera, type Stroke } from './view.ts';
import { million, money, rules } from './words.ts';

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;
const stage = $('stage');
const canvas = $<HTMLCanvasElement>('map');
const pins = { from: $('from'), to: $('to') };
const speeds = $<HTMLSelectElement>('speed');
const places = $<HTMLSelectElement>('site');

/** Far enough from the edge of the map for the slopes of a road */
const INSIDE = 100;
/** Colours for lines that are being worked on, told apart also by people who do not see all colours */
const CREWS = ['#2a78d6', '#a03a6b', '#7d7a00', '#5b3fae'];
const RED: Stroke['colour'] = [0.64, 0.13, 0.11, 1];
const DARK: Stroke['colour'] = [0.17, 0.16, 0.15, 0.75];

async function inflate(base64: string): Promise<Uint8Array<ArrayBuffer>> {
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
    return new Uint8Array(await new Response(stream).arrayBuffer());
}

interface Site {
    map: GroundMap;
    about: Uint8Array;
    heights: Uint8Array;
    saved: Finished | undefined;
    today: Today | undefined;
}

const parse = <T>(bytes: Uint8Array): T => JSON.parse(new TextDecoder().decode(bytes)) as T;

async function open(i: number): Promise<Site> {
    const { about, heights, road } = sites[i]!;
    const [text, packed, saved] = await Promise.all([inflate(about), inflate(heights), road ? inflate(road) : undefined]);
    const map = new GroundMap(parse<About>(text), packed);
    const [finished, today] = saved ? parse<[Finished, Today | null]>(saved) : [];
    return { map, about: text, heights: new Uint8Array(map.heights.buffer), saved: finished, today: today ?? undefined };
}

const compiled = inflate(engine).then((bytes) => WebAssembly.compile(bytes));
const opened = new Map<number, Promise<Site>>();

// What is shown

$('licences').textContent = licences;

/** Where the map cannot be drawn, the page says why. */
function look(): View {
    try {
        return new View(canvas);
    } catch (error) {
        fail(error);
        throw error;
    }
}

const view = look();
const orbit = new Orbit();
const drawing = new Drawing($<HTMLCanvasElement>('profile'));
let site: Site;
let ends: { from: Place; to: Place };
let finished: Finished | undefined;
let drive: Drive | undefined;
let marked: number | undefined;
let crews: Crew[] = [];
let camera: Camera = orbit.camera();
let waiting = false;
let last = 0;

function repaint(): void {
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(paint);
}

function paint(now: number): void {
    waiting = false;
    if (drive) {
        drive.move(Math.min(0.1, (now - last) / 1000));
        camera = drive.camera();
        drawing.mark(drive.station);
        const signs = drive.signs().map((text) => Object.assign(document.createElement('li'), { textContent: text }));
        $('sign-list').replaceChildren(...signs);
        $('pause').textContent = drive.going ? 'Pause' : drive.station >= drive.length ? 'Once more' : 'Go on';
        $('faster').textContent = drive.faster === 8 ? 'Real speed' : 'Faster';
        if (drive.going) repaint();
    } else {
        camera = orbit.camera();
    }
    last = now;
    view.draw(camera);
    if (!site) return;
    for (const [name, pin] of Object.entries(pins) as ['from' | 'to', HTMLElement][]) put(pin, on(ends[name]));
    const at = marked === undefined || !finished ? undefined : stationAt(finished, marked);
    put($('dot'), at);
}

/** A place on the map, as the view sees it */
function on([x, y]: Place, z = site.map.height([x, y])): V3 {
    const [cx, cy] = site.map.middle;
    return [x - cx, y - cy, z];
}

function put(element: HTMLElement, at: V3 | undefined): void {
    const p = at && !drive ? project(view.matrix, at) : null;
    element.hidden = !p || Math.abs(p[0]) > 1.05 || Math.abs(p[1]) > 1.05;
    if (p) element.style.transform = `translate(${((p[0] + 1) / 2) * canvas.clientWidth}px, ${((1 - p[1]) / 2) * canvas.clientHeight}px)`;
}

function stationAt(f: Finished, station: number): V3 {
    const i = Math.min(Math.max(Math.round(station / f.step), 0), f.heights.length - 1);
    return on([f.across[15 * i + 6]!, f.across[15 * i + 7]!], f.across[15 * i + 8]!);
}

/** A line that floats a little above whatever is higher, the road or the ground */
function stroke(line: number[], colour: Stroke['colour'], width: number, beyond = 0): Stroke {
    const out = new Float32Array(line.length);
    for (let i = 0; i < line.length; i += 3) {
        const place: Place = [line[i]!, line[i + 1]!];
        out.set(on(place, Math.max(line[i + 2]!, site.map.height(place)) + 1.5), i);
    }
    return { places: out, colour, width, beyond };
}

const middleOf = (f: Finished): number[] => f.heights.flatMap((_, i) => f.across.slice(15 * i + 6, 15 * i + 9));

function lineSides(line: number[], step: number): { stations: number[]; ground: number[]; road: number[] } {
    const count = line.length / 3;
    const at = (i: number): Place => [line[3 * i]!, line[3 * i + 1]!];
    return {
        stations: Array.from({ length: count }, (_, i) => i * step),
        ground: Array.from({ length: count }, (_, i) => site.map.height(at(i))),
        road: Array.from({ length: count }, (_, i) => line[3 * i + 2]!),
    };
}

// Words and numbers

const whole = (x: number): string => Math.round(x).toLocaleString('en-US');
const make = <K extends keyof HTMLElementTagNameMap>(tag: K, text = '', className = ''): HTMLElementTagNameMap[K] =>
    Object.assign(document.createElement(tag), { textContent: text, className });

function say(text: string, bad = false): void {
    $('status').textContent = text;
    $('status').classList.toggle('bad', bad);
}

function fail(error: unknown): void {
    say(error instanceof Error ? error.message : String(error), true);
}

/** Whether the road is asked for where the road of today begins and ends */
const sameEnds = (): boolean => {
    const road = site.map.about.road;
    const near = (a: Place, b: Place): boolean => Math.hypot(a[0] - b[0], a[1] - b[1]) < 1;
    return near(ends.from, road[0]!) && near(ends.to, road.at(-1)!);
};

const ground = (): Stroke[] => [stroke(site.map.about.road.flatMap((p) => [p[0], p[1], 0]), DARK, 1.6)];

/** Shows a finished road, or nothing but the ground */
function show(f: Finished | undefined): void {
    finished = f;
    marked = undefined;
    $('result').hidden = !f;
    $('reset').hidden = !site.saved || f === site.saved;
    if (!f) {
        view.setRoad(null);
        view.setStrokes(ground());
        drawing.show(undefined);
        repaint();
        return;
    }
    view.setRoad(f.across);
    view.setStrokes([...ground(), stroke(middleOf(f), RED, 3, 700)]);
    drawing.show({ stations: f.heights.map((_, i) => i * f.step), ground: f.ground, road: f.heights }, f);
    const { cost, volumes, curves, grades, length, findings, overtaking, speed } = f.report;
    $('total').textContent = `$${million(cost.total)} million`;
    $('shape').textContent = `${(length / 1000).toFixed(2)} km for ${speed} mph, ${curves.length} curves, ${grades.vertices.length} crests and sags`;
    const row = (name: string, metres: number, dollars: number): HTMLElement => {
        const tr = make('tr');
        const head = make('th', name);
        head.scope = 'row';
        tr.append(head, make('td', `${(metres / 1000).toFixed(2)} km`), make('td', million(dollars)));
        return tr;
    };
    const rows = [row('This road', length, cost.total)];
    const today = sameEnds() && speed === site.map.about.speed ? site.today : undefined;
    if (today) rows.push(row('Today’s line, built anew', today.length, today.total));
    $('compare').querySelector('tbody')!.replaceChildren(...rows);
    $('compare').hidden = !today;
    $('proof').textContent =
        money(f.report) +
        (today ? ` Today’s line has a curve of about ${whole(today.sharpest)} m, sharper than the manual now allows for ${speed} mph.` : '');
    $('rules').textContent = rules(findings);
    $('findings').replaceChildren(
        ...findings.map((x) => {
            const li = make('li');
            const [sign, name] = x.kept ? ['✓', 'kept'] : x.must ? ['✗', 'broken'] : ['–', 'not'];
            const mark = make('span', sign, name);
            mark.setAttribute('role', 'img');
            mark.setAttribute('aria-label', { kept: 'Kept', broken: 'Broken', not: 'Advice, not kept' }[name]!);
            const body = make('div', x.what);
            body.append(make('small', `Asked: ${x.asked}. Found: ${x.found}. ${x.clause}`));
            if (x.station !== null) {
                const go = make('button', `Show ${(x.station / 1000).toFixed(2)} km`, 'where');
                go.type = 'button';
                go.onclick = () => visit(x.station!);
                body.append(go);
            }
            li.append(mark, body);
            return li;
        }),
    );
    const facts: [string, string][] = [
        ['Cut', `${whole(volumes.cut)} m³`],
        ['Filled', `${whole(volumes.fill)} m³`],
        ['Brought from elsewhere', `${whole(volumes.brought)} m³`],
        ['Taken away', `${whole(volumes.taken)} m³`],
        ['Carried along the road, on average', `${whole(volumes.carried / Math.max(volumes.fill, 1))} m`],
        ['Where one could overtake', `${Math.round(100 * overtaking)} %`],
    ];
    $('volumes').replaceChildren(...facts.flatMap(([a, b]) => [make('dt', a), make('dd', b)]));
    repaint();
}

function visit(station: number): void {
    if (!finished) return;
    leave();
    orbit.at = stationAt(finished, station);
    orbit.away = 320;
    orbit.zoom(1);
    mark(station);
    drawing.mark(station);
}

function mark(station: number | undefined): void {
    marked = station;
    repaint();
}
drawing.onmark = (station) => {
    if (drive) {
        if (station !== undefined) drive.station = station;
        repaint();
    } else mark(station);
};

// Laying out a road

interface Found {
    line: Line;
    curves: Curve[];
}

function stop(): void {
    for (const crew of crews) crew.stop();
    crews = [];
    $('stop').hidden = true;
    $('crews').hidden = true;
    $<HTMLButtonElement>('go').disabled = false;
}

const better = (a: Finished, b: Finished | undefined): boolean =>
    !b || a.broken < b.broken || (a.broken === b.broken && a.report.cost.total < b.report.cost.total);

async function layOut(): Promise<void> {
    leave();
    stop();
    show(undefined);
    $<HTMLButtonElement>('go').disabled = true;
    $('stop').hidden = false;
    say('Looking for lines…');
    const mine: Crew[] = [];
    crews = mine;
    const current = (): boolean => crews === mine;
    const module = await compiled.catch(() => undefined);
    if (!current()) return;
    if (!module) {
        stop();
        say('The engine did not start.', true);
        return;
    }
    const question = { ...ends, speed: Number(speeds.value), date: new Date().toISOString().slice(0, 10) };
    const count = Math.min(CREWS.length, Math.max(1, (navigator.hardwareConcurrency || 4) - 1));
    for (let i = 0; i < count; i++) mine.push(new Crew(module, site.about, site.heights));
    const list = $('crews');
    const items = mine.map((_, i) => {
        const li = make('li');
        const key = make('i');
        key.style.background = CREWS[i]!;
        const [what, cost] = [make('span', 'searching'), make('b')];
        li.append(key, what, cost);
        return { li, what, cost };
    });
    list.replaceChildren(...items.map((x) => x.li));
    list.hidden = false;
    const lines: (Line | undefined)[] = mine.map(() => undefined);
    let best: Finished | undefined;
    const redraw = (): void => {
        const strokes = lines.flatMap((l, i) => (l ? [stroke(l.line, colour(CREWS[i]!), 2.4)] : []));
        view.setStrokes([...ground(), ...strokes]);
        const cheapest = lines.filter((l) => l !== undefined).sort((a, b) => a.total - b.total)[0];
        if (cheapest) drawing.show(lineSides(cheapest.line, cheapest.length / (cheapest.line.length / 3 - 1)));
        repaint();
    };
    const tell = (i: number, line: Line): void => {
        lines[i] = line;
        items[i]!.what.textContent = `${(line.length / 1000).toFixed(2)} km, ${line.count} curves${line.over > 0.05 ? ', not yet within the rules' : ''}`;
        items[i]!.cost.textContent = `$${million(line.cost)} M`;
        redraw();
    };
    const failed = (news: News): void => {
        if (news.what === 'error') throw new Error(news.why);
    };
    try {
        const found: Found[] = [];
        await Promise.all(
            mine.map((crew, i) =>
                crew.ask({ ...question, way: i, lines: 2 }, (news) => {
                    failed(news);
                    if (news.what !== 'found' || !current()) return;
                    found.push({ line: news, curves: news.curves });
                    tell(i, news);
                }),
            ),
        );
        if (!current()) return;
        found.sort((a, b) => a.line.total - b.line.total);
        if (found.length === 0) throw new Error('No road fits between these places for this speed. Try a lower speed, or places farther apart.');
        say('Moving the curves of the best lines…');
        lines.fill(undefined);
        await Promise.all(
            mine.map(async (crew, i) => {
                const start = found[i];
                if (!start) {
                    items[i]!.li.remove();
                    return;
                }
                tell(i, start.line);
                await crew.ask({ ...question, curves: start.curves }, (news) => {
                    failed(news);
                    if (!current()) return;
                    if (news.what === 'better' || news.what === 'stricter') tell(i, news);
                    if (news.what === 'given up') items[i]!.what.textContent = `given up: ${news.why}`;
                    if (news.what !== 'finished') return;
                    items[i]!.what.textContent = `finished${news.broken ? `, ${news.broken} rules broken` : ''}`;
                    items[i]!.cost.textContent = `$${million(news.report.cost.total)} M`;
                    if (better(news, best)) best = news;
                });
            }),
        );
        if (!current()) return;
        if (!best) throw new Error('None of the lines has a profile that keeps all rules. Try a lower speed, or other places.');
        stop();
        say('');
        show(best);
    } catch (error) {
        if (!current()) return;
        stop();
        view.setStrokes(ground());
        drawing.show(undefined);
        repaint();
        fail(error);
    }
}

function colour(hex: string): Stroke['colour'] {
    const n = parseInt(hex.slice(1), 16);
    return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255, 1];
}

// The site

let chosen = 0;

async function choose(i: number): Promise<void> {
    chosen = i;
    leave();
    stop();
    say('');
    $<HTMLButtonElement>('go').disabled = true;
    if (!opened.has(i)) opened.set(i, open(i));
    const next = await opened.get(i)!;
    if (chosen !== i) return; // Another place was chosen in the meantime.
    site = next;
    const { road, speed } = site.map.about;
    speeds.value = String(speed);
    ends = { from: road[0]!, to: road.at(-1)! };
    view.setMap(site.map);
    orbit.show(site.map, road, canvas.clientWidth / canvas.clientHeight);
    show(site.saved);
    for (const pin of Object.values(pins)) pin.hidden = false;
    $<HTMLButtonElement>('go').disabled = false;
}

/** Puts an end of the road somewhere else. The road that was shown no longer fits then. */
function move(which: 'from' | 'to', to: Place): void {
    if (!site.map.contains(to, INSIDE)) return;
    ends[which] = to;
    if (crews.length > 0) stop();
    say('');
    show(undefined);
}

for (const [which, pin] of Object.entries(pins) as ['from' | 'to', HTMLElement][]) {
    pin.addEventListener('pointerdown', (e) => {
        pin.setPointerCapture(e.pointerId);
        e.preventDefault();
        pin.focus();
    });
    pin.addEventListener('pointermove', (e) => {
        if (!pin.hasPointerCapture(e.pointerId)) return;
        const box = canvas.getBoundingClientRect();
        const [x, y] = [(2 * (e.clientX - box.left)) / box.width - 1, 1 - (2 * (e.clientY - box.top)) / box.height];
        const place = pick(site.map, camera, x, y, box.width / box.height);
        if (place) move(which, place);
    });
    pin.addEventListener('keydown', (e) => {
        const by = { ArrowUp: [0, 1], ArrowDown: [0, -1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] }[e.key];
        if (!by) return;
        e.preventDefault();
        const size = e.shiftKey ? 100 : 20;
        move(which, [ends[which][0] + by[0]! * size, ends[which][1] + by[1]! * size]);
    });
}

// The map moves

const fingers = new Map<number, { x: number; y: number }>();
canvas.addEventListener('contextmenu', (e) => e.preventDefault());
canvas.addEventListener('pointerdown', (e) => {
    canvas.setPointerCapture(e.pointerId);
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
});
for (const end of ['pointerup', 'pointercancel'] as const) canvas.addEventListener(end, (e) => fingers.delete(e.pointerId));
canvas.addEventListener('pointermove', (e) => {
    const old = fingers.get(e.pointerId);
    if (!old || drive) return;
    const [dx, dy] = [e.clientX - old.x, e.clientY - old.y];
    const other = [...fingers].find(([id]) => id !== e.pointerId)?.[1];
    if (other) {
        const [a, b] = [Math.hypot(old.x - other.x, old.y - other.y), Math.hypot(e.clientX - other.x, e.clientY - other.y)];
        const angle = (x: number, y: number): number => Math.atan2(y - other.y, x - other.x);
        let turned = angle(e.clientX, e.clientY) - angle(old.x, old.y);
        if (Math.abs(turned) > Math.PI) turned -= 2 * Math.PI * Math.sign(turned);
        orbit.zoom(a / Math.max(b, 1));
        orbit.rotate(-turned, 0);
        orbit.move(dx / 2, dy / 2, canvas.clientHeight);
    } else if (e.shiftKey || (e.buttons & 6) !== 0) {
        orbit.rotate(dx * 0.006, dy * 0.005);
    } else {
        orbit.move(dx, dy, canvas.clientHeight);
    }
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    repaint();
});
canvas.addEventListener(
    'wheel',
    (e) => {
        e.preventDefault();
        if (drive) return;
        orbit.zoom(Math.exp(Math.max(-60, Math.min(60, e.deltaY * (e.deltaMode ? 20 : 1))) * 0.004));
        repaint();
    },
    { passive: false },
);
canvas.addEventListener('keydown', (e) => {
    if (drive) return;
    const by = { ArrowUp: [0, 1], ArrowDown: [0, -1], ArrowLeft: [1, 0], ArrowRight: [-1, 0] }[e.key];
    if (by && e.shiftKey) orbit.rotate(-by[0]! * 0.12, -by[1]! * 0.08);
    else if (by) orbit.move(by[0]! * 60, by[1]! * 60, canvas.clientHeight);
    else if (e.key === '+' || e.key === '=') orbit.zoom(0.8);
    else if (e.key === '-') orbit.zoom(1.25);
    else return;
    e.preventDefault();
    repaint();
});
new ResizeObserver(repaint).observe(stage);

// Driving

function leave(): void {
    if (!drive || !finished) return;
    const { station } = drive;
    drive = undefined;
    $('signs').hidden = true;
    orbit.at = stationAt(finished, station);
    orbit.away = 1500;
    orbit.zoom(1);
    repaint();
}

$('drive').onclick = () => {
    if (!finished) return;
    drive = new Drive(finished, site.map);
    marked = undefined;
    last = performance.now();
    $('signs').hidden = false;
    $('pause').focus();
    repaint();
};
const pause = (): void => {
    if (!drive) return;
    if (!drive.going && drive.station >= drive.length) drive.station = 0;
    drive.going = !drive.going;
    last = performance.now();
    repaint();
};
$('pause').onclick = pause;
$('faster').onclick = () => {
    if (drive) drive.faster = { 1: 2, 2: 4, 4: 8 }[drive.faster] ?? 1;
    repaint();
};
$('leave').onclick = leave;
document.addEventListener('keydown', (e) => {
    if (drive && e.key === 'Escape') leave();
});

$('xml').onclick = () => {
    if (!finished) return;
    const link = make('a');
    link.href = URL.createObjectURL(new Blob([finished.xml], { type: 'application/xml' }));
    link.download = `${site.map.about.title.toLowerCase().replaceAll(/[^a-z0-9]+/g, '-')}.xml`;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 10_000);
};
$('ask').addEventListener('submit', (e) => {
    e.preventDefault();
    void layOut();
});
$('stop').onclick = () => {
    stop();
    say('Stopped.');
    show(undefined);
};
$('reset').onclick = () => void choose(places.selectedIndex);
speeds.replaceChildren(...[25, 30, 35, 40, 45, 50, 55, 60].map((v) => Object.assign(make('option', `${v} mph`), { value: String(v) })));

const titles = await Promise.all(sites.map(async (s) => parse<About>(await inflate(s.about))));
places.replaceChildren(...titles.map((a, i) => Object.assign(make('option', a.title), { value: String(i) })));
places.onchange = () => void choose(places.selectedIndex);
await choose(0);
