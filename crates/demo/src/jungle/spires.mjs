// Additional Blue spire growth habits for the game. Use the same field
// sampler and face-connected support check as the original plant catalogue.
import { start, save, curve, blade, polar, origin, turn, phi, sin, cos } from '../../../../art/subjects/field-botany/field.mjs';

const sea = 25, blue = 31, teal = 32, ice = 33, umber = 104;
const up = y => [0, y, 0];

// Crown base, leader height, lower spread, tier count, leaf count, droop,
// trunk lean, crest height. Lengths in metres, on the usual 25 cm lattice.
const habits = [
    [2.8,  6.2, 3.4, 4, 7, 1.5, 0.35, 1.5], // young, low skirt
    [5.2, 12.3, 3.2, 6, 6, 2.2, 0.65, 2.3], // high, narrow crown
    [4.3,  8.5, 4.7, 4, 8, 2.5, 0.55, 1.6], // spreading umbrella
    [4.8,  9.6, 3.9, 4, 6, 2.1, 2.35, 2.1], // swept to one side
    [5.1,  9.5, 3.1, 4, 6, 1.9, 0.40, 1.7], // twin leaders
];

function spire(habit, phase) {
    const [base, height, radius, tiers, count, drop, lean, crest] = habits[habit];
    const angle = phase * phi + habit * 0.91;
    const top = height + 0.45 * sin(phase * 4.1 + habit);
    const axis = y => polar(up(y), angle, lean * (y / top) ** 2);
    const trunk = habit === 0 ? 0.43 : 0.56;
    const fork = habit === 4;
    const split = 3.15;
    const h = fork ? split : top;
    curve(t => axis(t * (h + 0.25) - 0.25), 14, trunk, fork ? 0.46 : 0.29, umber);
    for (let j = 0; j < 5; j++) {
        curve(t => polar(origin, angle + turn * j / 5, t * 3 * trunk, 1.55 * (1 - t) ** 2 - 0.2),
            5, 0.38, 0.21, umber);
    }
    function crown(at, tip, scale, rotation) {
        for (let i = 0; i < tiers; i++) {
            const t = i / (tiers - 1);
            const y = base + (tip - base - 0.37) * t;
            const n = count - (t > 0.7 ? 1 : 0);
            const r = radius * scale * (1 - 0.58 * t);
            // Irregular attachment heights break up the repeated rings. A
            // whole tier shares a shade so its silhouette stays legible.
            for (let j = 0; j < n; j++) {
                const a = rotation + i * 0.57 + turn * j / n;
                const s = sin(3.7 * j + 5.1 * i + rotation);
                const p = at(y + 0.22 * s);
                const wind = habit === 3 ? 0.26 * cos(a - angle) : 0;
                const end = polar(p, a, r * (1 + wind + 0.1 * s), -drop * (1 - 0.54 * t + 0.11 * s));
                const shade = i === tiers - 1 ? teal : i % 2 ? sea : blue;
                blade(p, end, (0.84 + 0.054 * radius) * (1 - 0.35 * t) * scale, 0.36, shade,
                    { arch: 0.32 * r, roll: 0.15 * s, tip: teal, point: 0.64, scallop: 0.22, ribs: 4 });
            }
        }
        // The crest is visible even when another tree hides the trunk.
        // Use a low rosette, a spear, a rounded cap or a swept fan.
        const p = at(tip);
        if (habit === 2 || (fork && tip < top)) {
            for (let i = 0; i < 7; i++) {
                const a = rotation + turn * i / 7;
                blade(p, polar(p, a, 1.84 * scale, -0.53 + 0.21 * sin(i * 3.9)),
                    0.69, 0.31, teal, { arch: 0.78, tip: sea, band: 0.81 });
            }
        } else if (habit === 3) {
            for (let i = -2; i <= 2; i++) {
                blade(p, polar(p, angle + i * 0.53, 1.93 - 0.11 * i * i, 1.3 - 0.26 * i * i),
                    0.5, 0.24, teal, { arch: 0.38, tip: ice });
            }
        } else {
            const reach = habit === 0 ? 1.83 : habit === 1 ? 0.87 : 1.29;
            for (let i = 0; i < 6; i++) {
                const f = i / 6;
                blade(p, polar(p, rotation + phi * i, reach * (0.27 + f), crest * (1 - 1.08 * f)),
                    0.43, 0.23, teal, { arch: 0.16, tip: ice, band: 0.53, point: 0.8 });
            }
        }
    }
    if (!fork) return crown(axis, top, 1, angle);
    for (const side of [-1, 1]) {
        const tip = side < 0 ? top - 1.9 : top;
        const at = y => polar(axis(y), angle, side * 1.68 * (1 - Math.exp(-(y - split) * 0.65)));
        curve(t => at(split + (tip - split) * t), 10, 0.36, 0.26, umber);
        crown(at, tip, side < 0 ? 0.78 : 0.94, angle + side);
    }
}

for (let i = 0; i < Number(process.argv[2]); i++) {
    start();
    spire(i % habits.length, Math.floor(i / habits.length));
    save('spire-' + i);
}
