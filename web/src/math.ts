/** Small vectors and 4x4 matrices, column by column as WebGL wants them */

export type V3 = [number, number, number];
export type M4 = Float32Array;

export const add = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const times = (a: V3, f: number): V3 => [a[0] * f, a[1] * f, a[2] * f];
export const dot = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const unit = (a: V3): V3 => times(a, 1 / (Math.hypot(...a) || 1));
export const mix = (a: number, b: number, part: number): number => a + (b - a) * part;

export function multiply(a: M4, b: M4): M4 {
    const out = new Float32Array(16);
    for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) out[4 * c + r]! += a[4 * k + r]! * b[4 * c + k]!;
    return out;
}

export function perspective(angle: number, aspect: number, near: number, far: number): M4 {
    const f = 1 / Math.tan(angle / 2);
    return new Float32Array([f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) / (near - far), -1, 0, 0, (2 * far * near) / (near - far), 0]);
}

/** From `eye` towards `at`, with `up` upwards */
export function look(eye: V3, at: V3, up: V3): M4 {
    const back = unit(sub(eye, at));
    const right = unit(cross(up, back));
    const top = cross(back, right);
    return new Float32Array([
        right[0], top[0], back[0], 0, right[1], top[1], back[1], 0, right[2], top[2], back[2], 0,
        -dot(right, eye), -dot(top, eye), -dot(back, eye), 1,
    ]);
}

/** Where a point is on the screen, from -1 to 1, and how far away; `null` behind the camera */
export function project(m: M4, p: V3): V3 | null {
    const [x, y, , w] = [0, 1, 2, 3].map((r) => m[r]! * p[0] + m[4 + r]! * p[1] + m[8 + r]! * p[2] + m[12 + r]!) as [number, number, number, number];
    return w > 0 ? [x / w, y / w, w] : null;
}
