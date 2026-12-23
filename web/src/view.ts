/** Draws the ground with its contour lines, the finished road cut into it, and lines on top. */

import type { GroundMap } from './map.ts';
import { look, multiply, perspective, sub, type M4, type V3 } from './math.ts';

export interface Camera {
    eye: V3;
    at: V3;
    up: V3;
    angle: number;
    near: number;
    far: number;
    /** 0 looks at a map, 1 sits in a car: then there is a sky, and colours are those outside */
    outside: number;
}

export interface Stroke {
    /** East, north, height for each place, seen from the middle of the map */
    places: Float32Array;
    colour: [number, number, number, number];
    /** In pixels of the page */
    width: number;
    /** Only drawn if the camera is farther than this from what it looks at */
    beyond?: number;
}

const GROUND_VERTEX = `#version 300 es
precision highp float;
uniform highp usampler2D uHeights;
uniform mat4 uView;
uniform vec3 uShape; // the distance between two heights, the unit of heights, the lowest
uniform ivec2 uCount;
out vec3 vAt;
out vec3 vUp;
float height(ivec2 p) {
    return float(texelFetch(uHeights, clamp(p, ivec2(0), uCount - 1), 0).r) * uShape.y + uShape.z;
}
void main() {
    ivec2 p = ivec2(gl_VertexID % uCount.x, gl_VertexID / uCount.x);
    vUp = vec3(height(p - ivec2(1, 0)) - height(p + ivec2(1, 0)), height(p - ivec2(0, 1)) - height(p + ivec2(0, 1)), 2.0 * uShape.x);
    vAt = vec3((vec2(p) - 0.5 * vec2(uCount - 1)) * uShape.x, height(p));
    gl_Position = uView * vec4(vAt, 1.0);
}`;

const COMMON = `
uniform vec3 uEye;
uniform float uOutside;
uniform vec2 uRange;
const vec3 SUN = vec3(-0.52, 0.55, 0.65);
vec3 far(vec3 colour, vec3 at) {
    float away = length(at - uEye);
    return mix(colour, vec3(0.78, 0.85, 0.90), uOutside * (1.0 - exp(-away * away / 1.6e7)));
}`;

/** What the ground looks like: a map with contour lines, or grass and rock */
const GROUND = `
float contour(float z, float gap) {
    float k = z / gap;
    float width = fwidth(k);
    float away = abs(fract(k - 0.5) - 0.5) / max(width, 1e-6);
    return (1.0 - smoothstep(0.5, 1.3, away)) * (1.0 - smoothstep(0.12, 0.45, width));
}
vec3 ground(vec3 at, vec3 up) {
    float high = clamp((at.z - uRange.x) / (uRange.y - uRange.x), 0.0, 1.0);
    vec3 paper = mix(mix(vec3(0.76, 0.83, 0.69), vec3(0.93, 0.90, 0.78), smoothstep(0.0, 0.55, high)), vec3(0.97, 0.95, 0.92), smoothstep(0.5, 1.0, high));
    vec3 grass = mix(vec3(0.46, 0.49, 0.27), vec3(0.67, 0.60, 0.38), smoothstep(0.1, 0.9, high));
    grass = mix(grass, vec3(0.47, 0.41, 0.35), smoothstep(0.18, 0.42, 1.0 - up.z));
    vec3 lit = mix(paper, grass, uOutside) * (0.42 + 0.72 * max(dot(up, normalize(SUN)), 0.0));
    float lines = max(0.45 * contour(at.z, 10.0), 0.85 * contour(at.z, 50.0)) * (1.0 - uOutside);
    return far(mix(lit, vec3(0.55, 0.36, 0.22), lines), at);
}`;

const GROUND_FRAGMENT = `#version 300 es
precision highp float;
in vec3 vAt;
in vec3 vUp;
uniform sampler2D uMask;
uniform vec4 uMasked; // where the mask begins, and one over its size
out vec4 colour;
${COMMON}
${GROUND}
void main() {
    vec3 all_ = ground(vAt, normalize(vUp));
    vec2 m = (vAt.xy - uMasked.xy) * uMasked.zw;
    if (uMasked.z > 0.0 && all(greaterThan(m, vec2(0.0))) && all(lessThan(m, vec2(1.0))) && texture(uMask, m).r > 0.95) discard;
    colour = vec4(all_, 1.0);
}`;

const ROAD_VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aAt;
layout(location = 1) in vec3 aWhat; // metres from the middle, metres to the end of the slope, and what it is
uniform mat4 uView;
out vec3 vAt;
out vec3 vWhat;
void main() {
    vAt = aAt;
    vWhat = aWhat;
    gl_Position = uView * vec4(aAt, 1.0);
}`;

/** What a part of the road is: its surface, a slope in a cut, a slope of a fill */
const SURFACE = 0;
const CUT = 1;
const FILL = 2;
/** So many points a slope has */
const WING = 14;

const ROAD_FRAGMENT = `#version 300 es
precision highp float;
in vec3 vAt;
in vec3 vWhat;
uniform float uLane;
out vec4 colour;
${COMMON}
${GROUND}
float stripe(float from, float to) {
    float x = vWhat.x;
    float soft = max(fwidth(x), 1e-4);
    // Where a pixel is wider than the stripe, it gets as much of its colour as the stripe covers.
    return clamp((min(x + 0.5 * soft, to) - max(x - 0.5 * soft, from)) / soft, 0.0, 1.0);
}
void main() {
    vec3 up = normalize(cross(dFdx(vAt), dFdy(vAt)));
    if (up.z < 0.0) up = -up;
    vec3 natural = ground(vAt, up);
    float light = 0.42 + 0.72 * max(dot(up, normalize(SUN)), 0.0);
    vec3 c;
    if (vWhat.z < 0.5) {
        c = mix(vec3(0.36, 0.36, 0.38), vec3(0.33, 0.33, 0.34), uOutside);
        float white = max(stripe(uLane - 0.06, uLane + 0.06), stripe(-uLane - 0.06, -uLane + 0.06));
        float yellow = max(stripe(0.07, 0.17), stripe(-0.17, -0.07));
        c = mix(mix(c, vec3(0.95), white), vec3(0.95, 0.70, 0.12), yellow);
    } else if (vWhat.z < 1.5) {
        c = mix(vec3(0.84, 0.55, 0.27), vec3(0.58, 0.46, 0.33), uOutside);
    } else {
        c = mix(vec3(0.27, 0.62, 0.57), vec3(0.52, 0.50, 0.34), uOutside);
    }
    // Behind the end of a slope, the ground is as it was.
    colour = vec4(vWhat.z > 0.5 && vWhat.y < 0.0 ? natural : far(c * light, vAt), 1.0);
}`;

const MASK_VERTEX = `#version 300 es
layout(location = 0) in vec3 aAt;
uniform vec4 uMasked;
void main() {
    gl_Position = vec4((aAt.xy - uMasked.xy) * uMasked.zw * 2.0 - 1.0, 0.0, 1.0);
}`;

const MASK_FRAGMENT = `#version 300 es
precision mediump float;
out vec4 colour;
void main() {
    colour = vec4(1.0);
}`;

const LINE_VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aFrom;
layout(location = 1) in vec3 aTo;
uniform mat4 uView;
uniform vec2 uPixel;
uniform float uWidth;
void main() {
    vec4 a = uView * vec4(aFrom, 1.0);
    vec4 b = uView * vec4(aTo, 1.0);
    const float NEAR = 0.5;
    if (a.w < NEAR && b.w < NEAR) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }
    if (a.w < NEAR) a = mix(a, b, (NEAR - a.w) / (b.w - a.w));
    if (b.w < NEAR) b = mix(b, a, (NEAR - b.w) / (a.w - b.w));
    vec2 way = (b.xy / b.w - a.xy / a.w) / uPixel;
    way = length(way) > 1e-4 ? normalize(way) : vec2(1.0, 0.0);
    int corner = int[6](0, 1, 2, 2, 1, 3)[gl_VertexID];
    vec4 p = corner < 2 ? a : b;
    float ahead = corner < 2 ? -1.0 : 1.0;
    float side = corner % 2 == 0 ? -1.0 : 1.0;
    p.xy += (vec2(-way.y, way.x) * side + 0.35 * way * ahead) * 0.5 * uWidth * uPixel * p.w;
    p.z -= 4e-4 * p.w;
    gl_Position = p;
}`;

const LINE_FRAGMENT = `#version 300 es
precision mediump float;
uniform vec4 uColour;
out vec4 colour;
void main() {
    colour = vec4(uColour.rgb * uColour.a, uColour.a);
}`;

class Program {
    readonly program: WebGLProgram;
    private readonly places = new Map<string, WebGLUniformLocation | null>();
    private readonly gl: WebGL2RenderingContext;
    constructor(gl: WebGL2RenderingContext, vertex: string, fragment: string) {
        this.gl = gl;
        this.program = gl.createProgram();
        for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
            const shader = gl.createShader(kind)!;
            gl.shaderSource(shader, text);
            gl.compileShader(shader);
            if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(shader) ?? 'shader');
            gl.attachShader(this.program, shader);
        }
        gl.linkProgram(this.program);
        if (!gl.getProgramParameter(this.program, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(gl.getProgramInfoLog(this.program) ?? 'program');
    }

    at(name: string): WebGLUniformLocation | null {
        if (!this.places.has(name)) this.places.set(name, this.gl.getUniformLocation(this.program, name));
        return this.places.get(name)!;
    }
}

export class View {
    readonly canvas: HTMLCanvasElement;
    /** What the camera does to a place, seen from the middle of the map */
    matrix: M4 = new Float32Array(16);
    private readonly gl: WebGL2RenderingContext;
    private readonly ground: Program;
    private readonly road: Program;
    private readonly masking: Program;
    private readonly line: Program;
    private map: GroundMap | undefined;
    private range: [number, number] = [0, 1];
    private readonly heights: WebGLTexture;
    private readonly mask: WebGLTexture;
    private readonly frame: WebGLFramebuffer;
    private masked: [number, number, number, number] = [0, 0, 0, 0];
    private readonly nothing: WebGLVertexArrayObject;
    private readonly cells: WebGLBuffer;
    private cellCount = 0;
    private readonly roadArray: WebGLVertexArrayObject;
    private readonly roadPoints: WebGLBuffer;
    private readonly roadFaces: WebGLBuffer;
    private faceCount = 0;
    private lane = 3.6576;
    private strokes: { array: WebGLVertexArrayObject; buffer: WebGLBuffer; count: number; stroke: Stroke }[] = [];

    constructor(canvas: HTMLCanvasElement) {
        const gl = canvas.getContext('webgl2', { antialias: true, alpha: false });
        if (!gl) throw new Error('This page needs WebGL 2, which this browser does not offer.');
        this.canvas = canvas;
        this.gl = gl;
        this.ground = new Program(gl, GROUND_VERTEX, GROUND_FRAGMENT);
        this.road = new Program(gl, ROAD_VERTEX, ROAD_FRAGMENT);
        this.masking = new Program(gl, MASK_VERTEX, MASK_FRAGMENT);
        this.line = new Program(gl, LINE_VERTEX, LINE_FRAGMENT);
        this.heights = gl.createTexture();
        this.mask = gl.createTexture();
        this.frame = gl.createFramebuffer();
        this.nothing = gl.createVertexArray();
        this.cells = gl.createBuffer();
        this.roadArray = gl.createVertexArray();
        this.roadPoints = gl.createBuffer();
        this.roadFaces = gl.createBuffer();
        gl.bindVertexArray(this.roadArray);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.roadPoints);
        for (const i of [0, 1]) {
            gl.enableVertexAttribArray(i);
            gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 24, 12 * i);
        }
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.roadFaces);
        gl.bindVertexArray(null);
    }

    setMap(map: GroundMap): void {
        const { gl } = this;
        const { columns, rows, lowest, unit } = map.about;
        this.map = map;
        const [low, high] = map.heights.reduce(([a, b], h) => [Math.min(a, h), Math.max(b, h)], [65535, 0]);
        this.range = [lowest + unit * low, lowest + unit * high];
        gl.pixelStorei(gl.UNPACK_ALIGNMENT, 2);
        gl.bindTexture(gl.TEXTURE_2D, this.heights);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.R16UI, columns, rows, 0, gl.RED_INTEGER, gl.UNSIGNED_SHORT, map.heights);
        for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, gl.NEAREST);
        for (const p of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, p, gl.CLAMP_TO_EDGE);
        const faces = new Uint32Array(6 * (columns - 1) * (rows - 1));
        let n = 0;
        for (let j = 0; j + 1 < rows; j++) {
            for (let i = 0; i + 1 < columns; i++) {
                const a = j * columns + i;
                for (const corner of [a, a + 1, a + columns + 1, a, a + columns + 1, a + columns]) faces[n++] = corner;
            }
        }
        gl.bindVertexArray(this.nothing);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.cells);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, faces, gl.STATIC_DRAW);
        gl.bindVertexArray(null);
        this.cellCount = n;
        this.setRoad(null);
    }

    /** `across`: five places for each station, from the left to the right, on the map */
    setRoad(across: number[] | null): void {
        const { gl, map } = this;
        this.masked = [0, 0, 0, 0];
        this.faceCount = 0;
        if (!across || !map) return;
        const [cx, cy] = map.middle;
        const count = across.length / 15;
        // For each station from the left to the right: a slope, the surface, and the other slope. Next to a long slope there may be a short one.
        // So a slope is drawn as far as the longest nearby goes, and what lies behind its own end follows the ground. That leaves no holes.
        const COLUMNS = 2 * WING + 3;
        const points = new Float32Array(count * COLUMNS * 6);
        const at = (i: number, k: number): V3 => [across[15 * i + 3 * k]! - cx, across[15 * i + 3 * k + 1]! - cy, across[15 * i + 3 * k + 2]!];
        const flat = (a: V3, b: V3): number => Math.hypot(a[0] - b[0], a[1] - b[1]);
        const long = [[0, 1], [4, 3]].map(([toe, edge]) => {
            const own = Array.from({ length: count }, (_, i) => flat(at(i, toe!), at(i, edge!)));
            return own.map((_, i) => 1 + Math.max(...own.slice(Math.max(0, i - 2), i + 3)));
        });
        for (let i = 0; i < count; i++) {
            const put = (k: number, p: V3, side: number, left: number, what: number): void => points.set([...p, side, left, what], (i * COLUMNS + k) * 6);
            const middle = at(i, 2);
            for (const side of [0, 1]) {
                const [toe, edge] = [at(i, side ? 4 : 0), at(i, side ? 3 : 1)];
                const own = flat(toe, edge);
                const end = map.drawn([toe[0] + cx, toe[1] + cy]);
                const kind = toe[2] > edge[2] ? CUT : FILL;
                const wide = flat(edge, middle);
                const column = (k: number): number => (side ? COLUMNS - 1 - k : k);
                for (let k = 0; k < WING; k++) {
                    // The first one hides under the ground.
                    const out = k === 0 ? long[side]![i]! + 4 : (long[side]![i]! * (WING - 1 - k)) / (WING - 2);
                    const [x, y] = [0, 1].map((c) => edge[c]! + ((edge[c]! - middle[c]!) / wide) * out) as [number, number];
                    const natural = map.drawn([x + cx, y + cy]) - (k === 0 ? 1.5 : 0);
                    put(column(k), [x, y, out <= own ? edge[2] + ((end - edge[2]) * out) / own : natural], 0, own - out, kind);
                }
                put(column(WING), edge, side ? -wide : wide, 0, SURFACE);
            }
            put(WING + 1, middle, 0, 0, SURFACE);
        }
        const faces: number[] = [];
        const cover: number[] = [];
        for (let i = 0; i + 1 < count; i++) {
            for (let k = 0; k + 1 < COLUMNS; k++) {
                if (k === WING - 1 || k === WING + 2) continue; // between the edge of the slope and that of the surface
                const [a, b, c, d] = [i * COLUMNS + k, i * COLUMNS + k + 1, (i + 1) * COLUMNS + k, (i + 1) * COLUMNS + k + 1];
                faces.push(a, b, c, b, d, c);
                if (k !== 0 && k !== COLUMNS - 2) cover.push(a, b, c, b, d, c);
            }
        }
        gl.bindVertexArray(this.roadArray);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.roadPoints);
        gl.bufferData(gl.ARRAY_BUFFER, points, gl.STATIC_DRAW);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(cover), gl.STATIC_DRAW);
        this.cover(points, COLUMNS, cover.length);
        gl.bindVertexArray(this.roadArray);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(faces), gl.STATIC_DRAW);
        gl.bindVertexArray(null);
        this.faceCount = faces.length;
    }

    /** Draws from above where the road and its slopes are, so that the ground can be left out there. */
    private cover(points: Float32Array, columns: number, count: number): void {
        const { gl } = this;
        let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
        for (let i = 0; i < points.length; i += 6) {
            if ((i / 6) % columns === 0 || (i / 6) % columns === columns - 1) continue;
            [x0, y0, x1, y1] = [Math.min(x0, points[i]!), Math.min(y0, points[i + 1]!), Math.max(x1, points[i]!), Math.max(y1, points[i + 1]!)];
        }
        const size = Math.max(x1 - x0, y1 - y0) + 20;
        this.masked = [x0 - 10, y0 - 10, 1 / size, 1 / size];
        const pixels = Math.min(4096, gl.getParameter(gl.MAX_TEXTURE_SIZE) as number);
        gl.bindTexture(gl.TEXTURE_2D, this.mask);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, pixels, pixels, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
        for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, gl.LINEAR);
        for (const p of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, p, gl.CLAMP_TO_EDGE);
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.mask, 0);
        gl.viewport(0, 0, pixels, pixels);
        gl.disable(gl.DEPTH_TEST);
        gl.disable(gl.BLEND);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.useProgram(this.masking.program);
        gl.uniform4f(this.masking.at('uMasked'), ...this.masked);
        gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, 0);
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    }

    setStrokes(strokes: Stroke[]): void {
        const { gl } = this;
        for (const old of this.strokes) {
            gl.deleteVertexArray(old.array);
            gl.deleteBuffer(old.buffer);
        }
        this.strokes = strokes.filter((s) => s.places.length >= 6).map((stroke) => {
            const array = gl.createVertexArray();
            const buffer = gl.createBuffer();
            gl.bindVertexArray(array);
            gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
            gl.bufferData(gl.ARRAY_BUFFER, stroke.places, gl.STATIC_DRAW);
            for (const i of [0, 1]) {
                gl.enableVertexAttribArray(i);
                gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 12, 12 * i);
                gl.vertexAttribDivisor(i, 1);
            }
            gl.bindVertexArray(null);
            return { array, buffer, count: stroke.places.length / 3 - 1, stroke };
        });
    }

    draw(camera: Camera): void {
        const { gl, map, canvas } = this;
        const scale = Math.min(window.devicePixelRatio || 1, 2);
        const [w, h] = [Math.max(1, Math.round(canvas.clientWidth * scale)), Math.max(1, Math.round(canvas.clientHeight * scale))];
        if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
        this.matrix = multiply(perspective(camera.angle, w / h, camera.near, camera.far), look(camera.eye, camera.at, camera.up));
        gl.viewport(0, 0, w, h);
        const sky = camera.outside;
        gl.clearColor(0.914 - 0.134 * sky, 0.902 - 0.052 * sky, 0.863 + 0.037 * sky, 1);
        gl.enable(gl.DEPTH_TEST);
        gl.disable(gl.BLEND);
        gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
        if (!map) return;
        const { cell, columns, rows, lowest, unit } = map.about;
        const common = (p: Program): void => {
            gl.useProgram(p.program);
            gl.uniformMatrix4fv(p.at('uView'), false, this.matrix);
            gl.uniform3f(p.at('uEye'), ...camera.eye);
            gl.uniform1f(p.at('uOutside'), camera.outside);
            gl.uniform2f(p.at('uRange'), ...this.range);
        };
        common(this.ground);
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D, this.mask);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, this.heights);
        gl.uniform1i(this.ground.at('uHeights'), 0);
        gl.uniform1i(this.ground.at('uMask'), 1);
        gl.uniform3f(this.ground.at('uShape'), cell, unit, lowest);
        gl.uniform2i(this.ground.at('uCount'), columns, rows);
        gl.uniform4f(this.ground.at('uMasked'), ...this.masked);
        gl.bindVertexArray(this.nothing);
        gl.drawElements(gl.TRIANGLES, this.cellCount, gl.UNSIGNED_INT, 0);
        if (this.faceCount > 0) {
            common(this.road);
            gl.uniform1f(this.road.at('uLane'), this.lane);
            gl.bindVertexArray(this.roadArray);
            gl.drawElements(gl.TRIANGLES, this.faceCount, gl.UNSIGNED_INT, 0);
        }
        gl.enable(gl.BLEND);
        gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        gl.depthMask(false);
        gl.useProgram(this.line.program);
        gl.uniformMatrix4fv(this.line.at('uView'), false, this.matrix);
        gl.uniform2f(this.line.at('uPixel'), 2 / w, 2 / h);
        const away = Math.hypot(...sub(camera.eye, camera.at));
        for (const { array, count, stroke } of this.strokes) {
            if (camera.outside > 0 || away < (stroke.beyond ?? 0)) continue;
            gl.uniform1f(this.line.at('uWidth'), stroke.width * scale);
            gl.uniform4f(this.line.at('uColour'), ...stroke.colour);
            gl.bindVertexArray(array);
            gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, count);
        }
        gl.depthMask(true);
        gl.bindVertexArray(null);
    }
}
