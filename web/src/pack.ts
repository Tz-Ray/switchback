/** Heights are whole numbers of 16 bits. Neighbours are alike, so what is stored is only by how much each differs from what the ones to its left
 * and below let one expect. First come all low bytes and then all high bytes, which a general compressor makes small. */

function expected(h: Uint16Array, i: number, columns: number): number {
    const left = i % columns > 0;
    const below = i >= columns;
    if (left && below) return h[i - 1]! + h[i - columns]! - h[i - columns - 1]!;
    return left ? h[i - 1]! : below ? h[i - columns]! : 0;
}

export function pack(h: Uint16Array, columns: number): Uint8Array {
    const out = new Uint8Array(2 * h.length);
    for (let i = 0; i < h.length; i++) {
        const off = ((h[i]! - expected(h, i, columns)) << 16) >> 16;
        const code = ((off << 1) ^ (off >> 31)) & 0xffff; // small numbers for small differences, whatever their sign
        out[i] = code & 255;
        out[h.length + i] = code >> 8;
    }
    return out;
}

export function unpack(bytes: Uint8Array, columns: number): Uint16Array {
    const h = new Uint16Array(bytes.length / 2);
    for (let i = 0; i < h.length; i++) {
        const code = bytes[i]! | (bytes[h.length + i]! << 8);
        h[i] = expected(h, i, columns) + ((code >>> 1) ^ -(code & 1));
    }
    return h;
}
