// Hiệu ứng vẽ bằng Cairo: quả cầu óng ánh kiểu Siri và dải "cực quang" dọc mép dưới viên thuốc.
// Cả hai nhận (thời gian, mức âm, chế độ) từ Animator và tự vẽ lại; màu lấy từ stylesheet.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';
import Cairo from 'cairo';

/** Chế độ chuyển động: nghe (theo mức âm), bận (xoáy nhanh), êm (chậm, mờ). */
export const Mode = Object.freeze({LISTEN: 'listen', BUSY: 'busy', CALM: 'calm'});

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

/** Quả cầu: nền chàm, ba đốm màu xoay bên trong, điểm sáng trắng, quầng sáng ngoài. */
export const Orb = GObject.registerClass(
class IsletOrb extends EffectArea {
    _init() {
        super._init({style_class: 'islet-orb', y_align: Clutter.ActorAlign.CENTER});
    }

    _loadColors() {
        // 1: nền sáng, 2: nền tối, 3-5: đốm màu, 6: quầng sáng ngoài
        this._colors = readColors(this, '-islet-orb-color', 6, [1, 1, 1, 1]);
    }

    vfunc_repaint() {
        const cr = this.get_context();
        const [w, h] = this.get_surface_size();
        const c = this._colors;
        const cx = w / 2, cy = h / 2;
        const listen = this._mode === Mode.LISTEN;
        const pulse = listen ? this._level : 0.15 + 0.1 * Math.sin(this._t * 2);
        const r = Math.min(w, h) * 0.36 * (1 + 0.14 * pulse);
        const speed = this._mode === Mode.BUSY ? 2.6 : listen ? 1.2 + 2 * this._level : 0.6;
        const t = this._t * speed;

        // Quầng sáng ngoài
        radial(cr, cx, cy, r * 1.45, c[5], 0.55 + 0.45 * pulse);

        cr.save();
        cr.arc(cx, cy, r, 0, 2 * Math.PI);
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
        cr.$dispose();
    }
});

/** Dải cực quang: các đốm màu dẹt trôi ngang dọc mép dưới, sáng và rộng ra theo mức âm. */
export const Aurora = GObject.registerClass(
class IsletAurora extends EffectArea {
    _init() {
        super._init({
            style_class: 'islet-aurora',
            x_expand: true,
            y_expand: true,
            y_align: Clutter.ActorAlign.END,
        });
    }

    _loadColors() {
        this._colors = readColors(this, '-islet-aurora-color', 4, [1, 1, 1, 1]);
    }

    vfunc_repaint() {
        const cr = this.get_context();
        const [w, h] = this.get_surface_size();
        const listen = this._mode === Mode.LISTEN;
        const energy = listen
            ? 0.35 + 0.65 * this._level
            : this._mode === Mode.BUSY ? 0.45 + 0.15 * Math.sin(this._t * 3) : 0.25;
        const speed = this._mode === Mode.BUSY ? 0.9 : listen ? 0.5 + this._level : 0.25;
        const t = this._t * speed;
        const blobs = 7;
        cr.setOperator(Cairo.Operator.ADD);
        for (let i = 0; i < blobs; i++) {
            const color = this._colors[i % this._colors.length] ?? [1, 1, 1, 1];
            // Mỗi đốm trôi qua lại quanh một vị trí riêng, không đều nhau.
            const home = (i + 0.5) / blobs;
            const x = w * (home + 0.12 * Math.sin(t * (0.7 + i * 0.23) + i * 1.7));
            const rx = w * (0.1 + 0.05 * energy + 0.03 * Math.sin(t * 1.3 + i));
            const ry = h * (0.55 + 0.6 * energy);
            cr.save();
            cr.translate(x, h);
            cr.scale(rx / ry, 1);
            radial(cr, 0, 0, ry, color, energy);
            cr.restore();
        }
        cr.$dispose();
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
