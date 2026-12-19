// Hiệu ứng vẽ bằng Cairo: quả cầu óng ánh kiểu Siri và viền sáng chạy quanh viên thuốc.
// Cả hai nhận (thời gian, mức âm, chế độ) từ Animator và tự vẽ lại; màu lấy từ stylesheet.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';
import Cairo from 'cairo';

/** Chế độ chuyển động: nghe (theo mức âm), bận (xoáy nhanh), êm (chậm, mờ). */
export const Mode = Object.freeze({LISTEN: 'listen', BUSY: 'busy', CALM: 'calm'});

const TAU = 2 * Math.PI;

function readColors(widget, prefix, count, fallback) {
    const node = widget.get_theme_node();
    const colors = [];
    for (let i = 1; i <= count; i++) {
        const [found, c] = node.lookup_color(`${prefix}-${i}`, false);
        colors.push(found ? [c.red / 255, c.green / 255, c.blue / 255, c.alpha / 255] : fallback);
    }
    return colors;
}

function radial(cr, x, y, r, [red, green, blue, alpha], strength) {
    const g = new Cairo.RadialGradient(x, y, 0, x, y, r);
    g.addColorStopRGBA(0, red, green, blue, alpha * strength);
    g.addColorStopRGBA(0.55, red, green, blue, alpha * strength * 0.45);
    g.addColorStopRGBA(1, red, green, blue, 0);
    cr.setSource(g);
    cr.arc(x, y, r, 0, 2 * Math.PI);
    cr.fill();
}

function quadTo(cr, x0, y0, qx, qy, x1, y1) {
    cr.curveTo(
        x0 + (2 / 3) * (qx - x0), y0 + (2 / 3) * (qy - y0),
        x1 + (2 / 3) * (qx - x1), y1 + (2 / 3) * (qy - y1),
        x1, y1,
    );
}

/** Màu tại vị trí u (0..1) trên vòng màu: nội suy mượt, màu cuối nối về màu đầu. */
function colorAt(colors, u) {
    const n = colors.length;
    const x = ((u % 1) + 1) % 1 * n;
    const i = Math.floor(x);
    const f = x - i;
    const s = f * f * (3 - 2 * f);
    const a = colors[i % n];
    const b = colors[(i + 1) % n];
    return [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, a[2] + (b[2] - a[2]) * s];
}

/** Đường hình chữ nhật bo tròn bán kính r, vẽ theo chiều kim đồng hồ. */
function roundedRectPath(cr, x, y, w, h, r) {
    cr.newPath();
    cr.arc(x + r, y + r, r, Math.PI, 1.5 * Math.PI);
    cr.arc(x + w - r, y + r, r, 1.5 * Math.PI, 2 * Math.PI);
    cr.arc(x + w - r, y + h - r, r, 0, 0.5 * Math.PI);
    cr.arc(x + r, y + h - r, r, 0.5 * Math.PI, Math.PI);
    cr.closePath();
}

/** Điểm ở độ dài cung s dọc chu vi hình chữ nhật bo tròn w×h bán kính r. */
function perimeterPoint(w, h, r, s) {
    const straightX = Math.max(0, w - 2 * r);
    const straightY = Math.max(0, h - 2 * r);
    const arc = Math.PI * r / 2;
    // [độ dài, kiểu, ...]: line = x0, y0, dx, dy; arc = cx, cy, góc đầu.
    const segs = [
        [straightX, 'line', r, 0, 1, 0],
        [arc, 'arc', w - r, r, -Math.PI / 2],
        [straightY, 'line', w, r, 0, 1],
        [arc, 'arc', w - r, h - r, 0],
        [straightX, 'line', w - r, h, -1, 0],
        [arc, 'arc', r, h - r, Math.PI / 2],
        [straightY, 'line', 0, h - r, 0, -1],
        [arc, 'arc', r, r, Math.PI],
    ];
    let t = s;
    for (const seg of segs) {
        if (t <= seg[0]) {
            if (seg[1] === 'line')
                return [seg[2] + seg[4] * t, seg[3] + seg[5] * t];
            const a = seg[4] + t / r;
            return [seg[2] + r * Math.cos(a), seg[3] + r * Math.sin(a)];
        }
        t -= seg[0];
    }
    return [r, 0];
}

/** Các lớp nét của viền sáng: [độ rộng, alpha], từ quầng rộng mờ tới nét hẹp rõ. */
// [độ dày nét, alpha, bước lấy mẫu]: lớp ngoài rộng và nhoè nên vẽ đoạn dài hơn, đỡ số lệnh vẽ mỗi khung.
const GLOW_LAYERS = [
    [14, 0.10, 3],
    [8, 0.18, 3],
    [4, 0.32, 2],
    [1.5, 0.95, 1],
];

const EffectArea = GObject.registerClass(
class IsletEffectArea extends St.DrawingArea {
    _init(params) {
        super._init(params);
        this._t = 0;
        this._level = 0;
        this._mode = Mode.CALM;
        this._colors = [];
    }

    vfunc_style_changed() {
        super.vfunc_style_changed();
        this._loadColors();
        this.queue_repaint();
    }

    update(t, level, mode) {
        this._t = t;
        this._level = level;
        this._mode = mode;
        if (this.mapped)
            this.queue_repaint();
    }
});

/** Biểu tượng bên trái viên thuốc: mèo Neko (mặc định) hoặc quả cầu óng ánh kiểu Siri. */
export const Orb = GObject.registerClass(
class IsletOrb extends EffectArea {
    _init() {
        super._init({style_class: 'islet-orb', y_align: Clutter.ActorAlign.CENTER});
        this._avatar = 'neko';
        this._error = false;
    }

    setAvatar(avatar) {
        const next = avatar === 'orb' ? 'orb' : 'neko';
        if (next === this._avatar)
            return;
        this._avatar = next;
        this.queue_repaint();
    }

    setError(isError) {
        const next = !!isError;
        if (next === this._error)
            return;
        this._error = next;
        this.queue_repaint();
    }

    _loadColors() {
        // 1: nền sáng, 2: nền tối, 3-5: đốm màu (hồng, xanh, tím), 6: quầng sáng ngoài
        this._colors = readColors(this, '-islet-orb-color', 6, [1, 1, 1, 1]);
    }

    vfunc_repaint() {
        const cr = this.get_context();
        const [w, h] = this.get_surface_size();
        if (this._avatar === 'orb')
            this._drawOrb(cr, w, h);
        else
            this._drawNeko(cr, w, h);
        cr.$dispose();
    }

    _drawOrb(cr, w, h) {
        const c = this._colors;
        const cx = w / 2, cy = h / 2;
        const listen = this._mode === Mode.LISTEN;
        const pulse = listen ? this._level : 0.15 + 0.1 * Math.sin(this._t * 2);
        const r = Math.min(w, h) * 0.36 * (1 + 0.14 * pulse);
        const speed = this._mode === Mode.BUSY ? 2.6 : listen ? 1.2 + 2 * this._level : 0.6;
        const t = this._t * speed;

        // Quầng không to hơn vùng vẽ, kẻo bị cắt thành ô vuông.
        radial(cr, cx, cy, Math.min(r * 1.45, Math.min(w, h) / 2), c[5], 0.55 + 0.45 * pulse);

        cr.save();
        cr.arc(cx, cy, r, 0, TAU);
        cr.clip();
        const base = new Cairo.RadialGradient(cx - r * 0.35, cy - r * 0.4, r * 0.1, cx, cy, r * 1.05);
        base.addColorStopRGBA(0, ...c[0]);
        base.addColorStopRGBA(1, ...c[1]);
        cr.setSource(base);
        cr.paint();
        cr.setOperator(Cairo.Operator.SCREEN);
        [[2, 0], [3, 2.1], [4, 4.2]].forEach(([i, off]) => {
            const a = t + off;
            radial(cr, cx + Math.cos(a) * r * 0.45, cy + Math.sin(a * 1.3) * r * 0.45, r * 0.85, c[i], 0.9);
        });
        cr.setOperator(Cairo.Operator.OVER);
        radial(cr, cx - r * 0.35, cy - r * 0.42, r * 0.45, [1, 1, 1, 1], 0.75);
        cr.restore();
    }

    _drawNeko(cr, w, h) {
        const s = Math.min(w, h);
        const cx = w / 2;
        const mode = this._mode;
        const listen = mode === Mode.LISTEN;
        const busy = mode === Mode.BUSY;
        const lv = listen ? this._level : 0;
        const t = this._t;
        const isErr = this._error;

        const bob = busy ? Math.sin(t * 5.2) * s * 0.025 : listen ? -lv * s * 0.03 : Math.sin(t * 1.8) * s * 0.015;
        const cy = h * 0.56 + bob;
        const rx = s * 0.33 * (1 + lv * 0.05);
        const ry = s * 0.28 * (1 + lv * 0.04);

        // Màu neon đồng bộ hòn đảo (đỏ-cam khi báo lỗi).
        const aura = isErr ? [1.0, 0.35, 0.45, 0.75] : [0.58, 0.42, 1.0, 0.65];
        const edgeA = isErr ? [1.0, 0.45, 0.52, 0.95] : [1.0, 0.32, 0.84, 0.95];
        const edgeB = isErr ? [1.0, 0.65, 0.32, 0.95] : [0.25, 0.88, 1.0, 0.95];
        const innerEar = isErr ? [1.0, 0.48, 0.52, 0.75] : [1.0, 0.42, 0.80, 0.72];
        const eyeColor = isErr ? [1.0, 0.86, 0.88, 1.0] : [0.80, 0.98, 1.0, 1.0];

        // Quầng sáng mềm phía sau đầu mèo.
        radial(cr, cx, cy - s * 0.04, Math.min(s * 0.48, s / 2), aura, 0.42 + 0.48 * (listen ? lv : busy ? 0.35 : 0.15));

        // Hàm vẽ một tai mèo (trái/phải) có thể khẽ vểnh khi đang nghe hoặc suy nghĩ.
        const drawEar = side => {
            const wiggle = listen ? lv * 0.14 : busy ? Math.sin(t * 4.5 + side) * 0.07 : 0;
            const bx1 = cx + side * rx * 0.86;
            const by1 = cy - ry * 0.32;
            const bx2 = cx + side * rx * 0.28;
            const by2 = cy - ry * 0.86;
            const tipX = cx + side * rx * (0.86 + wiggle * 0.35);
            const tipY = cy - ry * (1.58 + wiggle * 0.4);

            cr.save();
            cr.newPath();
            cr.moveTo(bx1, by1);
            quadTo(cr, bx1, by1, tipX + side * rx * 0.12, (by1 + tipY) * 0.52, tipX, tipY);
            quadTo(cr, tipX, tipY, (tipX + bx2) * 0.48, tipY + ry * 0.12, bx2, by2);
            cr.closePath();

            const g = new Cairo.LinearGradient(tipX, tipY, cx, cy);
            g.addColorStopRGBA(0, 0.16, 0.14, 0.46, 1);
            g.addColorStopRGBA(1, 0.06, 0.07, 0.24, 1);
            cr.setSource(g);
            cr.fillPreserve();
            cr.setLineWidth(Math.max(1.2, s * 0.028));
            cr.setLineJoin(Cairo.LineJoin.ROUND);
            const eg = new Cairo.LinearGradient(tipX, tipY, bx2, by2);
            eg.addColorStopRGBA(0, ...(side < 0 ? edgeA : edgeB));
            eg.addColorStopRGBA(1, 0.55, 0.38, 1.0, 0.9);
            cr.setSource(eg);
            cr.stroke();

            // Tai trong màu hồng dịu.
            const ix1 = cx + side * rx * 0.72;
            const iy1 = cy - ry * 0.48;
            const ix2 = cx + side * rx * 0.40;
            const iy2 = cy - ry * 0.78;
            const itX = cx + side * rx * (0.76 + wiggle * 0.25);
            const itY = cy - ry * (1.28 + wiggle * 0.28);
            cr.newPath();
            cr.moveTo(ix1, iy1);
            cr.lineTo(itX, itY);
            cr.lineTo(ix2, iy2);
            cr.closePath();
            cr.setSourceRGBA(...innerEar);
            cr.fill();
            cr.restore();
        };
        drawEar(-1);
        drawEar(1);

        // Đầu mèo (oval mềm, hơi bầu ở hai má).
        const headPath = () => {
            cr.newPath();
            cr.moveTo(cx, cy - ry);
            cr.curveTo(cx + rx * 0.78, cy - ry, cx + rx * 1.08, cy - ry * 0.32, cx + rx, cy + ry * 0.14);
            cr.curveTo(cx + rx * 0.96, cy + ry * 0.85, cx + rx * 0.48, cy + ry * 1.02, cx, cy + ry * 0.98);
            cr.curveTo(cx - rx * 0.48, cy + ry * 1.02, cx - rx * 0.96, cy + ry * 0.85, cx - rx, cy + ry * 0.14);
            cr.curveTo(cx - rx * 1.08, cy - ry * 0.32, cx - rx * 0.78, cy - ry, cx, cy - ry);
            cr.closePath();
        };

        headPath();
        const headFill = new Cairo.RadialGradient(cx - rx * 0.2, cy - ry * 0.45, ry * 0.1, cx, cy, rx * 1.2);
        headFill.addColorStopRGBA(0, isErr ? 0.30 : 0.22, isErr ? 0.10 : 0.18, isErr ? 0.24 : 0.56, 1);
        headFill.addColorStopRGBA(0.65, 0.08, 0.09, 0.30, 1);
        headFill.addColorStopRGBA(1, 0.04, 0.05, 0.18, 1);
        cr.setSource(headFill);
        cr.fillPreserve();

        // Viền sáng gradient hồng -> tím -> xanh ngọc.
        const strokeGrad = new Cairo.LinearGradient(cx - rx, cy - ry, cx + rx, cy + ry);
        strokeGrad.addColorStopRGBA(0, ...edgeA);
        strokeGrad.addColorStopRGBA(0.5, 0.54, 0.36, 1.0, 0.95);
        strokeGrad.addColorStopRGBA(1, ...edgeB);
        cr.setSource(strokeGrad);
        cr.setLineWidth(Math.max(1.3, s * 0.03));
        cr.stroke();

        // Đôi má hồng dịu.
        radial(cr, cx - rx * 0.58, cy + ry * 0.26, rx * 0.28, [1.0, 0.42, 0.76, 1], listen ? 0.36 + 0.2 * lv : 0.28);
        radial(cr, cx + rx * 0.58, cy + ry * 0.26, rx * 0.28, [1.0, 0.42, 0.76, 1], listen ? 0.36 + 0.2 * lv : 0.28);

        // Mắt mèo: chớp tự nhiên khi CALM, liếc khi BUSY, mở sáng tròn khi LISTEN.
        const blinkPhase = t % 3.8;
        const blinking = !listen && !busy && !isErr && blinkPhase > 3.62;
        const eyeY = cy - ry * 0.08;
        const eyeOffX = rx * 0.38;
        const gazeX = busy ? Math.sin(t * 2.8) * rx * 0.09 : 0;
        const gazeY = busy ? -ry * 0.04 : 0;

        for (const side of [-1, 1]) {
            const ex = cx + side * eyeOffX + gazeX;
            const ey = eyeY + gazeY;
            if (blinking) {
                cr.setLineCap(Cairo.LineCap.ROUND);
                cr.setLineWidth(Math.max(1.4, s * 0.032));
                cr.setSourceRGBA(...eyeColor);
                cr.moveTo(ex - rx * 0.14, ey);
                quadTo(cr, ex - rx * 0.14, ey, ex, ey - ry * 0.12, ex + rx * 0.14, ey);
                cr.stroke();
            } else {
                const erx = rx * (isErr ? 0.14 : 0.13);
                const ery = ry * (listen ? 0.22 + lv * 0.05 : isErr ? 0.21 : 0.19);
                radial(cr, ex, ey, erx * 2.2, edgeB, listen ? 0.32 + lv * 0.25 : 0.22);
                cr.save();
                cr.translate(ex, ey);
                cr.scale(erx, ery);
                cr.arc(0, 0, 1, 0, TAU);
                cr.restore();
                cr.setSourceRGBA(...eyeColor);
                cr.fill();
                // Điểm sáng lấp lánh trong mắt.
                cr.arc(ex - erx * 0.32, ey - ery * 0.32, erx * 0.34, 0, TAU);
                cr.setSourceRGBA(1, 1, 1, 0.95);
                cr.fill();
            }
        }

        // Mũi nhỏ xíu hình tam giác bo.
        const noseY = cy + ry * 0.16;
        cr.setSourceRGBA(1.0, 0.56, 0.84, 0.92);
        cr.arc(cx, noseY, s * 0.02, 0, TAU);
        cr.fill();

        // Miệng mèo: cười `ω` khi yên/bận, mở tròn theo âm lượng khi nghe/đọc, hơi ngạc nhiên khi lỗi.
        cr.setLineCap(Cairo.LineCap.ROUND);
        cr.setLineJoin(Cairo.LineJoin.ROUND);
        cr.setLineWidth(Math.max(1.1, s * 0.023));
        cr.setSourceRGBA(0.92, 0.95, 1.0, 0.9);
        const mY = noseY + ry * 0.14;
        if (isErr) {
            cr.arc(cx, mY + ry * 0.05, rx * 0.08, 0, TAU);
            cr.stroke();
        } else if (listen && lv > 0.12) {
            const mh = ry * (0.06 + Math.min(lv, 1) * 0.18);
            const mw = rx * 0.11;
            cr.save();
            cr.translate(cx, mY + mh * 0.45);
            cr.scale(mw, mh);
            cr.arc(0, 0, 1, 0, TAU);
            cr.restore();
            cr.setSourceRGBA(1.0, 0.46, 0.78, 0.88);
            cr.fill();
        } else {
            cr.newPath();
            cr.moveTo(cx - rx * 0.15, mY);
            quadTo(cr, cx - rx * 0.15, mY, cx - rx * 0.075, mY + ry * 0.14, cx, mY + ry * 0.01);
            quadTo(cr, cx, mY + ry * 0.01, cx + rx * 0.075, mY + ry * 0.14, cx + rx * 0.15, mY);
            cr.stroke();
        }

        // Hai bên ria mèo mảnh.
        cr.setLineWidth(Math.max(0.8, s * 0.014));
        cr.setSourceRGBA(0.76, 0.88, 1.0, 0.48);
        for (const side of [-1, 1]) {
            cr.moveTo(cx + side * rx * 0.74, cy + ry * 0.16);
            cr.lineTo(cx + side * rx * 1.12, cy + ry * 0.08);
            cr.stroke();
            cr.moveTo(cx + side * rx * 0.74, cy + ry * 0.30);
            cr.lineTo(cx + side * rx * 1.10, cy + ry * 0.34);
            cr.stroke();
        }
    }
});

/**
 * Viền sáng chạy quanh viên thuốc: màu trôi vòng quanh đường viền bo tròn, sáng và dày lên theo mức âm.
 * Nghe thì theo giọng; bận thì một vệt sáng chạy vòng; êm thì mỏng, mờ, trôi chậm.
 */
export const Glow = GObject.registerClass(
class IsletGlow extends EffectArea {
    _init() {
        super._init({
            style_class: 'islet-glow',
            x_expand: true,
            y_expand: true,
        });
        this._repaintMs = 0;
        this._repaintCount = 0;
    }

    _loadColors() {
        this._colors = readColors(this, '-islet-glow-color', 5, [1, 1, 1, 1]);
    }

    /** Viền đổi chậm nên vẽ 30 khung mỗi giây là đủ mượt, đỡ một nửa CPU so với mỗi khung. */
    update(t, level, mode) {
        this._t = t;
        this._level = level;
        const changed = mode !== this._mode;
        this._mode = mode;
        if (this.mapped && (changed || !(t - this._paintedAt < 1 / 30))) {
            this._paintedAt = t;
            this.queue_repaint();
        }
    }

    vfunc_repaint() {
        const t0 = GLib.get_monotonic_time();
        const cr = this.get_context();
        const [w, h] = this.get_surface_size();
        if (w < 8 || h < 8 || !this._colors.length) {
            cr.$dispose();
            return;
        }

        // Lùi vào trong một chút để nét không chạm mép actor; chỉ vẽ phía trong hình bo tròn.
        const inset = 2;
        const x0 = inset, y0 = inset;
        const pw = w - 2 * inset, ph = h - 2 * inset;
        const r = Math.min(pw, ph) / 2;
        const perimeter = 2 * Math.max(0, pw - 2 * r) + 2 * Math.max(0, ph - 2 * r) + TAU * r;
        const n = Math.max(16, Math.round(perimeter / 6));
        const ds = perimeter / n;

        const mode = this._mode;
        const level = this._level;
        const t = this._t;
        const colors = this._colors;
        const speed = mode === Mode.LISTEN ? 0.12 + 0.45 * level
            : mode === Mode.BUSY ? 0.1 : 0.05;
        const shift = t * speed;
        const head = (t * 0.45) % 1;
        const calmBase = 0.5;

        // Điểm, màu và độ sáng cho từng đoạn, tính một lần cho mọi lớp nét.
        const pts = new Array(n + 1);
        for (let i = 0; i <= n; i++)
            pts[i] = perimeterPoint(pw, ph, r, i * ds);
        const cols = new Array(n);
        const bright = new Array(n);
        for (let i = 0; i < n; i++) {
            const u = (i + 0.5) / n;
            const y = (pts[i][1] + pts[i + 1][1]) / 2;
            const lower = Math.max(0, Math.min(1, (y - ph / 2) / (ph / 2)));
            const wave = (Math.sin(u * TAU * 2 + t * 1.9) +
                Math.sin(u * TAU * 3 - t * 2.7 + 1.3) +
                Math.sin(u * TAU * 5 + t * 4.1 + 2.1)) / 3;
            const rip = 0.8 + 0.2 * wave;
            let b;
            if (mode === Mode.LISTEN) {
                b = 0.35 + level * (rip + 0.1 * lower);
            } else if (mode === Mode.BUSY) {
                // Đuôi mờ dần sau đầu vệt (một phần ba chu vi), phía trước đầu vệt sáng lên dần trong một đoạn ngắn
                // để đầu không bị cụt.
                const d = (head - u + 1) % 1;
                const ahead = (u - head + 1) % 1;
                const tail = d < 1 / 3 ? Math.pow(1 - d * 3, 2) : 0;
                const lead = ahead < 0.05 ? Math.pow(1 - ahead / 0.05, 2) : 0;
                const streak = Math.max(tail, lead);
                b = calmBase + streak * 0.9;
            } else {
                b = calmBase + 0.08 * rip;
            }
            bright[i] = b;
            cols[i] = colorAt(colors, u + shift);
        }

        // Vẽ cả viền vào một nhóm rồi tô nhóm đó theo hình bo tròn một lần: clip thì Cairo phải cắt từng nét, chậm
        // gần gấp đôi.
        cr.pushGroup();
        for (const [lw, alpha, step] of GLOW_LAYERS) {
            // Vẽ mọi đoạn vào một nhóm rồi mới đặt alpha: các đầu nét chồng nhau không thành hạt.
            cr.pushGroup();
            cr.setLineCap(Cairo.LineCap.ROUND);
            cr.setLineJoin(Cairo.LineJoin.ROUND);
            for (let i = 0; i < n; i += step) {
                const j = Math.min(i + step, n);
                const mid = Math.min(i + (step >> 1), n - 1);
                const [red, green, blue] = cols[mid];
                cr.setSourceRGBA(red, green, blue, 1);
                cr.setLineWidth(lw * bright[mid]);
                cr.moveTo(pts[i][0] + x0, pts[i][1] + y0);
                cr.lineTo(pts[j][0] + x0, pts[j][1] + y0);
                cr.stroke();
            }
            cr.popGroupToSource();
            cr.paintWithAlpha(alpha);
        }
        cr.popGroupToSource();
        roundedRectPath(cr, x0, y0, pw, ph, r);
        cr.fill();
        cr.$dispose();

        // Đo thời gian vẽ; bài kiểm đọc dòng này trong shell.log.
        const ms = (GLib.get_monotonic_time() - t0) / 1000;
        this._repaintMs = this._repaintCount ? this._repaintMs * 0.9 + ms * 0.1 : ms;
        this._repaintCount++;
        if (this._repaintCount === 60)
            console.log(`Islet: glow repaint ${this._repaintMs.toFixed(2)} ms`);
    }
});

/**
 * Một nhịp chung cho các hiệu ứng: làm mượt mức âm và gọi update() mỗi khung hình.
 * Chỉ chạy khi viên thuốc đang hiện, để lúc ẩn không tốn CPU.
 */
export class Animator {
    constructor(actor, effects) {
        this._effects = effects;
        this._t = 0;
        this._level = 0;
        this._target = 0;
        this.mode = Mode.CALM;
        this._timeline = new Clutter.Timeline({actor, duration: 1000, repeat_count: -1});
        this._timeline.connect('new-frame', () => this._tick());
        // Shell tắt thì tự huỷ actor mà không gọi disable(): dừng nhịp trước khi các vùng vẽ bị giải phóng.
        actor.connect('destroy', () => this.stop());
        for (const e of effects)
            e.connect('destroy', () => this._effects.splice(this._effects.indexOf(e), 1));
    }

    get level() {
        return this._level;
    }

    setLevel(level) {
        this._target = Math.max(0, Math.min(1, level));
    }

    start() {
        if (!this._timeline.is_playing())
            this._timeline.start();
    }

    stop() {
        this._timeline?.stop();
        this._target = 0;
        this._level = 0;
    }

    _tick() {
        const dt = Math.min(this._timeline.get_delta() / 1000, 0.1);
        this._t += dt;
        // Lên nhanh, xuống chậm; không có tín hiệu mới thì mức tự giảm.
        const k = this._target > this._level ? 16 : 4;
        this._level += (this._target - this._level) * Math.min(1, dt * k);
        this._target *= Math.pow(0.2, dt);
        for (const e of this._effects)
            e.update(this._t, this.mode === Mode.LISTEN ? this._level : 0, this.mode);
    }

    destroy() {
        this._timeline.stop();
        this._timeline = null;
    }
}
