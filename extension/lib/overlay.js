// Giao diện Islet: viên thuốc ở giữa mép trên (quả cầu, chữ trạng thái, viền sáng) và thẻ trả lời
// riêng bên dưới (câu trả lời của Claude, câu hỏi xác nhận). Nhận trạng thái từ daemon, không tự quyết logic.
// Kích thước, màu, khoảng cách đọc từ stylesheet.css (các thuộc tính -islet-*), chỉnh ở đó.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Graphene from 'gi://Graphene';
import Meta from 'gi://Meta';
import Pango from 'gi://Pango';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

import {Animator, Glow, Mode, Orb} from './effects.js';
import {tr} from './i18n.js';
import {markdownToPango} from './markdown.js';

const LAYER2_STATES = new Set(['thinking', 'answering']);
const RESULT_STATES = new Set(['done', 'error']);
/** Khoá giữ nguyên khi daemon phát lại cùng trạng thái mà không kèm chúng. */
const STICKY_KEYS = ['layer', 'intent', 'transcript', 'detail', 'request_id', 'agent'];

/** Lỗi cục bộ (không có daemon) tự thu sau chừng này ms. */
const LOCAL_ERROR_MS = 4000;
/** Daemon quyết định lúc thu (gửi idle). Quá chừng này ms mà idle chưa tới thì tự thu, phòng daemon kẹt. */
const FALLBACK_HIDE_MS = 120000;
/** Chuột đang rê lên hòn đảo khi daemon về idle: kiểm lại sau chừng này ms. */
const HOVER_RECHECK_MS = 1200;

const PILL_TEXT = {
    listening: 'Đang nghe…',
    transcribing: 'Đang nhận dạng…',
    executing: 'Đang thực hiện…',
    confirm: 'Xác nhận?',
    done: 'Xong',
    error: 'Có lỗi',
};

/** Chữ viên thuốc theo trạng thái. `thinking`, `answering` ghi tên agent lớp 2 daemon gửi trong `agent`. */
function pillText(state, agent, lang = 'vi') {
    const who = agent || (lang === 'en' ? 'assistant' : 'trợ lý');
    if (state === 'thinking')
        return lang === 'en' ? `Asking ${who}…` : `Đang hỏi ${who}…`;
    if (state === 'answering')
        return lang === 'en' ? `${who} is replying…` : `${who} đang trả lời…`;
    if (lang === 'en') {
        const map = {
            listening: 'Listening…',
            transcribing: 'Transcribing…',
            executing: 'Running…',
            confirm: 'Confirm?',
            done: 'Done',
            error: 'Error',
        };
        return map[state] || '';
    }
    return PILL_TEXT[state] || '';
}

const MODE_OF = {
    listening: Mode.LISTEN,
    transcribing: Mode.BUSY,
    executing: Mode.BUSY,
    thinking: Mode.BUSY,
    answering: Mode.BUSY,
    confirm: Mode.CALM,
    done: Mode.CALM,
    error: Mode.CALM,
};

/**
 * Khung chứa một con: con luôn được bố trí ở kích thước "đích" (không bị bóp khi khung đang co giãn),
 * căn giữa theo chiều ngang, phần thừa bị cắt. Nhờ vậy khung nở ra như đang hé lộ nội dung.
 */
const RevealBin = GObject.registerClass(
class IsletRevealBin extends St.Widget {
    _init(params) {
        super._init({clip_to_allocation: true, ...params});
        this.childWidth = -1;
        this.fillHeight = false;
        // Con nội dung (bố trí theo childWidth); các con khác phủ cả khung, vẽ dưới nội dung.
        this.contentChild = null;
    }

    vfunc_allocate(box) {
        this.set_allocation(box);
        const inner = this.get_theme_node().get_content_box(box);
        const availW = inner.x2 - inner.x1;
        const content = this.contentChild ?? this.get_first_child();
        if (!content)
            return;
        for (const child of this.get_children()) {
            if (child === content)
                continue;
            // Toạ độ của con tính từ góc của khung này, không phải toạ độ của khung trong cha.
            const full = new Clutter.ActorBox();
            full.set_origin(0, 0);
            full.set_size(box.x2 - box.x1, box.y2 - box.y1);
            child.allocate(full);
        }
        const w = this.childWidth > 0 ? this.childWidth : availW;
        const h = this.fillHeight ? inner.y2 - inner.y1 : content.get_preferred_height(w)[1];
        const childBox = new Clutter.ActorBox();
        childBox.set_origin(inner.x1 + Math.round((availW - w) / 2), inner.y1);
        childBox.set_size(w, h);
        content.allocate(childBox);
    }
});

function chrome(widget) {
    const node = widget.get_theme_node();
    return {
        h: node.get_horizontal_padding() +
            node.get_border_width(St.Side.LEFT) + node.get_border_width(St.Side.RIGHT),
        v: node.get_vertical_padding() +
            node.get_border_width(St.Side.TOP) + node.get_border_width(St.Side.BOTTOM),
    };
}

/**
 * St chỉ áp style (cỡ chữ, padding) cho widget đã hiện trên màn hình. Thẻ đo kích thước khi còn ẩn (lần hiện đầu)
 * sẽ ra số nhỏ hơn thật và bị cắt; ép tính style cho cả cây trước khi đo.
 */
function ensureStyleDeep(actor) {
    if (actor instanceof St.Widget)
        actor.ensure_style();
    for (const child of actor.get_children())
        ensureStyleDeep(child);
}

function cssLength(widget, name, fallback) {
    const [found, value] = widget.get_theme_node().lookup_length(name, false);
    return found ? value : fallback;
}

function cssDouble(widget, name, fallback) {
    const [found, value] = widget.get_theme_node().lookup_double(name, false);
    return found ? value : fallback;
}

export class Overlay extends Signals.EventEmitter {
    /**
     * @param {object} opts
     * @param {number} opts.topOffset - khoảng cách từ mép dưới thanh trên cùng tới viên thuốc (px logic)
     */
    constructor(opts) {
        super();
        this._opts = {...opts};
        this._state = 'idle';
        this._data = {};
        this._transcript = '';
        this._reply = '';
        this._confirmTitle = '';
        this._shown = false;
        this._cardShown = false;
        this._hideTimer = 0;
        this._suppressTimer = 0;
        this._respondedId = null;
        this._turnIcon = null;
        this._speaking = false;
        // Trạng thái cuối daemon gửi (khác trạng thái đang vẽ khi còn giữ kết quả cho người đang rê chuột đọc).
        this._daemonState = 'idle';
        this._layoutQueued = 0;
        this._stickBottom = true;
        this._captureHidden = false;
        this._light = false;
        this._pinned = false;
        this._cardCollapsed = false;
        this._editing = false;
        this._turnStartUs = 0;
        this._toolSteps = [];
        this._elapsedTimer = 0;
        this._copyResetTimer = 0;
        this._followup = false;

        this._buildPill();
        this._buildCard();
        this._orb.setAvatar(this._opts.avatar ?? 'neko');
        this._animator = new Animator(this._pill, [this._orb, this._glow]);

        for (const actor of [this._card, this._pill])
            Main.layoutManager.addTopChrome(actor, {trackFullscreen: false});
        this._monitorsId = Main.layoutManager.connect('monitors-changed', () => this._relayout(false));
        this._fullscreenId = global.display.connect('in-fullscreen-changed', () => this._relayout(false));
    }

    // ---------- dựng giao diện ----------

    _buildPill() {
        this._pill = new RevealBin({
            name: 'islet-pill',
            style_class: 'islet-pill',
            reactive: true,
            track_hover: true,
            visible: false,
            pivot_point: new Graphene.Point({x: 0.5, y: 0.5}),
        });
        this._pill.fillHeight = true;

        // Viền sáng phủ cả viên thuốc, vẽ dưới nội dung.
        this._glow = new Glow();
        this._pill.add_child(this._glow);

        const inner = new St.Widget({
            style_class: 'islet-pill-inner',
            layout_manager: new Clutter.BinLayout(),
        });

        this._pillRow = new St.BoxLayout({style_class: 'islet-pill-row', x_expand: true, y_expand: true});
        this._orb = new Orb();
        this._orb.reactive = true;
        this._orb.connect('button-press-event', () => {
            if (this._speaking) {
                this.emit('stop-speaking-requested');
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._pillRow.add_child(this._orb);

        this._pillText = new St.Label({
            style_class: 'islet-pill-text',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._pillText.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._pillRow.add_child(this._pillText);

        this._statusIcon = new St.Icon({
            style_class: 'islet-status-icon',
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        this._pillRow.add_child(this._statusIcon);

        this._muteButton = new St.Button({
            name: 'islet-mute',
            style_class: 'islet-pill-btn',
            can_focus: false,
            visible: false,
            y_align: Clutter.ActorAlign.CENTER,
            child: new St.Icon({icon_name: 'audio-volume-high-symbolic', style_class: 'islet-close-icon'}),
        });
        this._muteButton.connect('clicked', () => this.emit('stop-speaking-requested'));
        this._pillRow.add_child(this._muteButton);

        this._expandButton = new St.Button({
            name: 'islet-expand',
            style_class: 'islet-pill-btn',
            can_focus: false,
            visible: false,
            y_align: Clutter.ActorAlign.CENTER,
            child: new St.Icon({icon_name: 'pan-down-symbolic', style_class: 'islet-close-icon'}),
        });
        this._expandButton.connect('clicked', () => {
            this._cardCollapsed = false;
            this._render();
        });
        this._pillRow.add_child(this._expandButton);

        this._typeButton = new St.Button({
            name: 'islet-type',
            style_class: 'islet-pill-btn',
            can_focus: false,
            y_align: Clutter.ActorAlign.CENTER,
            child: new St.Icon({icon_name: 'input-keyboard-symbolic', style_class: 'islet-close-icon'}),
        });
        this._typeButton.connect('clicked', () => this.startEdit());
        this._pillRow.add_child(this._typeButton);

        this._closeButton = new St.Button({
            name: 'islet-close',
            style_class: 'islet-close',
            can_focus: false,
            y_align: Clutter.ActorAlign.CENTER,
            child: new St.Icon({icon_name: 'window-close-symbolic', style_class: 'islet-close-icon'}),
        });
        this._closeButton.connect('clicked', () => this.dismiss());
        this._pillRow.add_child(this._closeButton);

        inner.add_child(this._pillRow);
        this._pill.add_child(inner);
        this._pillInner = inner;
        this._pill.contentChild = inner;
    }

    _buildCard() {
        this._card = new RevealBin({
            name: 'islet-card-frame',
            style_class: 'islet-card-frame',
            clip_to_allocation: false,
            reactive: true,
            track_hover: true,
            visible: false,
        });
        this._card.connect('notify::hover', () => this.emit('card-hover', this._card.hover));
        const card = new St.BoxLayout({
            style_class: 'islet-card',
            orientation: Clutter.Orientation.VERTICAL,
        });
        this._cardBox = card;

        this._cardHeader = new St.BoxLayout({style_class: 'islet-card-header', x_expand: true});
        this._query = new St.Label({style_class: 'islet-card-query', x_expand: true, reactive: true});
        this._setWrap(this._query);
        this._query.connect('button-press-event', () => {
            if (this._transcript && this._state !== 'confirm') {
                this.startEdit();
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._cardHeader.add_child(this._query);

        this._cardActions = new St.BoxLayout({
            style_class: 'islet-card-actions',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._copyIcon = new St.Icon({icon_name: 'edit-copy-symbolic', style_class: 'islet-action-icon'});
        this._copyButton = new St.Button({
            name: 'islet-copy',
            style_class: 'islet-action-btn',
            can_focus: false,
            visible: false,
            child: this._copyIcon,
        });
        this._copyButton.connect('clicked', () => this.copyReply());
        this._cardActions.add_child(this._copyButton);

        this._pinButton = new St.Button({
            name: 'islet-pin',
            style_class: 'islet-action-btn',
            can_focus: false,
            child: new St.Icon({icon_name: 'view-pin-symbolic', style_class: 'islet-action-icon'}),
        });
        this._pinButton.connect('clicked', () => {
            this._pinned = !this._pinned;
            if (this._pinned)
                this._pinButton.add_style_class_name('islet-action-active');
            else
                this._pinButton.remove_style_class_name('islet-action-active');
            if (!this._pinned && this._daemonState === 'idle')
                this._onIdle();
        });
        this._cardActions.add_child(this._pinButton);

        this._collapseButton = new St.Button({
            name: 'islet-collapse',
            style_class: 'islet-action-btn',
            can_focus: false,
            child: new St.Icon({icon_name: 'pan-up-symbolic', style_class: 'islet-action-icon'}),
        });
        this._collapseButton.connect('clicked', () => {
            this._cardCollapsed = true;
            this._render();
        });
        this._cardActions.add_child(this._collapseButton);

        this._followupButton = new St.Button({
            name: 'islet-followup',
            style_class: 'islet-action-btn',
            can_focus: false,
            visible: false,
            child: new St.Icon({icon_name: 'audio-input-microphone-symbolic', style_class: 'islet-action-icon'}),
        });
        this._followupButton.connect('clicked', () => this.emit('activate-requested'));
        this._cardActions.add_child(this._followupButton);

        this._cardHeader.add_child(this._cardActions);
        card.add_child(this._cardHeader);

        this._editEntry = new St.Entry({
            name: 'islet-edit-entry',
            style_class: 'islet-edit-entry',
            hint_text: 'Gõ câu hỏi hoặc sửa câu vừa nghe…',
            can_focus: true,
            visible: false,
        });
        this._editEntry.clutter_text.connect('activate', () => {
            const text = this._editEntry.get_text().trim();
            this._endEdit();
            if (text)
                this.emit('submit-text', text);
        });
        this._editEntry.clutter_text.connect('key-press-event', (_actor, event) => {
            if (event.get_key_symbol() === Clutter.KEY_Escape) {
                this._endEdit();
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        card.add_child(this._editEntry);

        this._activityLabel = new St.Label({style_class: 'islet-activity', visible: false});
        this._setWrap(this._activityLabel);
        card.add_child(this._activityLabel);

        this._replyLabel = new St.Label({style_class: 'islet-reply'});
        this._setWrap(this._replyLabel);
        const replyBox = new St.BoxLayout({orientation: Clutter.Orientation.VERTICAL});
        replyBox.add_child(this._replyLabel);
        this._replyScroll = new St.ScrollView({
            style_class: 'islet-reply-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.AUTOMATIC,
            overlay_scrollbars: true,
            child: replyBox,
        });
        this._replyBox = replyBox;
        const adj = this._replyScroll.vadjustment;
        adj.connect('notify::value', () => {
            this._stickBottom = adj.value >= adj.upper - adj.page_size - 4;
        });
        adj.connect('changed', () => {
            if (this._stickBottom)
                adj.value = adj.upper - adj.page_size;
        });
        card.add_child(this._replyScroll);

        this._dots = new St.BoxLayout({style_class: 'islet-dots', visible: false});
        for (let i = 0; i < 3; i++)
            this._dots.add_child(new St.Widget({style_class: 'islet-dot', y_align: Clutter.ActorAlign.CENTER}));
        card.add_child(this._dots);

        this._confirmLabel = new St.Label({style_class: 'islet-card-title'});
        this._setWrap(this._confirmLabel);
        card.add_child(this._confirmLabel);

        this._detail = new St.Label({style_class: 'islet-detail'});
        this._setWrap(this._detail);
        card.add_child(this._detail);

        this._hint = new St.Label({style_class: 'islet-hint'});
        this._setWrap(this._hint);
        card.add_child(this._hint);

        this._buttons = new St.BoxLayout({style_class: 'islet-buttons', x_align: Clutter.ActorAlign.END});
        this._denyButton = new St.Button({
            name: 'islet-deny', style_class: 'islet-button', label: 'Huỷ', can_focus: false,
        });
        this._allowButton = new St.Button({
            name: 'islet-allow', style_class: 'islet-button islet-button-primary', label: 'Đồng ý', can_focus: false,
        });
        this._denyButton.connect('clicked', () => this._respond('deny'));
        this._allowButton.connect('clicked', () => this._respond('allow'));
        this._buttons.add_child(this._denyButton);
        this._buttons.add_child(this._allowButton);
        card.add_child(this._buttons);

        this._card.add_child(card);
    }

    _setWrap(label) {
        const t = label.clutter_text;
        t.line_wrap = true;
        t.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
        t.ellipsize = Pango.EllipsizeMode.NONE;
    }

    // ---------- API cho extension ----------

    setLanguage(lang) {
        this._opts.lang = lang === 'en' ? 'en' : 'vi';
        this._denyButton.label = tr(this._opts.lang, 'ov_cancel');
        this._allowButton.label = tr(this._opts.lang, 'ov_allow');
        this._editEntry.hint_text = this._opts.lang === 'en'
            ? 'Type a prompt or edit transcript…'
            : 'Gõ câu hỏi hoặc sửa câu vừa nghe…';
    }

    get visible() {
        return this._shown;
    }

    get state() {
        return this._state;
    }

    get isEditing() {
        return this._editing;
    }

    get hasReply() {
        return this._reply.length > 0;
    }

    get isCardHovered() {
        return this._card.hover;
    }

    configure(opts) {
        Object.assign(this._opts, opts);
        if (opts.avatar !== undefined)
            this._orb.setAvatar(opts.avatar);
        this._relayout(false);
    }

    setLight(light) {
        this._light = !!light;
        for (const w of [this._card, this._cardBox]) {
            if (light)
                w.add_style_class_name('islet-light');
            else
                w.remove_style_class_name('islet-light');
        }
        if (this._shown && this._reply.length > 0)
            this._render();
    }

    /** Mở chế độ sửa/gõ câu hỏi ngay trên thẻ (không cướp focus trừ khi người dùng chủ động gọi). */
    startEdit() {
        this._editing = true;
        this._cardCollapsed = false;
        this._editEntry.set_text(this._transcript || '');
        this._editEntry.visible = true;
        this._wantCard = true;
        this._show();
        this._render();
        const laters = global.compositor.get_laters();
        laters.add(Meta.LaterType.BEFORE_REDRAW, () => {
            if (this._editing && this._editEntry.mapped) {
                global.stage.set_key_focus(this._editEntry);
                this._editEntry.clutter_text.set_cursor_position(-1);
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Mở ô gõ câu hỏi (gọi từ menu thanh trên cùng). */
    openTextInput() {
        if (!this._shown) {
            this._resetTurn();
            this._state = 'idle';
            this._data = {};
            this._show();
        }
        this.startEdit();
    }

    cancelEdit() {
        this._endEdit();
    }

    _endEdit() {
        if (!this._editing)
            return;
        this._editing = false;
        this._editEntry.visible = false;
        if (this._shown)
            this._render();
        if (this._daemonState === 'idle' && !this._pinned)
            this._onIdle();
    }

    copyReply() {
        if (!this._reply)
            return false;
        St.Clipboard.get_default().set_text(St.ClipboardType.CLIPBOARD, this._reply);
        this._copyIcon.icon_name = 'object-select-symbolic';
        if (this._copyResetTimer)
            GLib.source_remove(this._copyResetTimer);
        this._copyResetTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1200, () => {
            this._copyResetTimer = 0;
            this._copyIcon.icon_name = 'edit-copy-symbolic';
            return GLib.SOURCE_REMOVE;
        });
        return true;
    }

    confirmDefault() {
        if (this._state !== 'confirm' || this._editing)
            return false;
        if (!this._allowButton.reactive)
            return false;
        this._respond('allow');
        return true;
    }

    /** Trạng thái daemon gửi qua StateChanged (hoặc đọc từ property State khi daemon vừa xuất hiện). */
    setState(state, data = {}) {
        this._daemonState = state;
        if (state === 'idle') {
            this._endSuppress();
            this._onIdle();
            return;
        }
        if (this._suppressTimer) {
            // Vừa đóng: bỏ qua trạng thái daemon gửi trễ trước khi kịp xử lý Cancel, trừ lượt nghe mới.
            if (state !== 'listening')
                return;
            this._endSuppress();
        }
        this._apply(state, data);
        // Daemon quyết định lúc thu bằng cách gửi idle; hẹn giờ này chỉ phòng daemon kẹt.
        if (RESULT_STATES.has(state))
            this._scheduleHide(FALLBACK_HIDE_MS);
    }

    _apply(state, data) {
        const prev = this._state;
        // Phát lại cùng trạng thái (cùng câu hỏi nếu là confirm): `message`, `icon` theo lần mới (thiếu là không có,
        // ví dụ thinking lần hai bỏ "Gửi Claude…"); khoá định danh thiếu thì giữ của lần trước (lời nhắc
        // "Nói đồng ý hoặc huỷ" không kèm layer).
        if (this._shown && state === prev &&
            (state !== 'confirm' || !data.request_id || data.request_id === this._data.request_id)) {
            const kept = {};
            for (const k of STICKY_KEYS) {
                if (data[k] === undefined && this._data[k] !== undefined)
                    kept[k] = this._data[k];
            }
            data = {...kept, ...data};
        }
        // Lượt mới: hòn đảo đang ẩn, bắt đầu nghe (trừ follow-up giữ thẻ câu trả lời cũ), đang hiện kết quả mà
        // daemon chuyển sang việc khác, hoặc câu của trạng thái mới khác câu trước.
        const isFollowup = state === 'listening' && !!data.followup;
        const prevSaid = this._data.transcript;
        const newTurn = !isFollowup && (
            !this._shown ||
            (state === 'listening' && prev !== 'listening') ||
            (RESULT_STATES.has(prev) && !RESULT_STATES.has(state)) ||
            (prev !== 'listening' && prevSaid !== undefined && data.transcript !== undefined &&
                data.transcript !== prevSaid));
        if (newTurn)
            this._resetTurn();
        this._followup = isFollowup;
        if (data.transcript !== undefined)
            this._transcript = data.transcript;
        // Daemon gửi icon lúc executing; kết quả done cùng lượt dùng lại icon đó.
        if (data.icon && state !== 'error')
            this._turnIcon = data.icon;
        if (state === 'confirm' && (prev !== 'confirm' || data.request_id !== this._data.request_id))
            this._confirmTitle = data.message ?? '';
        // Theo dõi Live Activity cho các bước công cụ của agent lớp 2.
        if (LAYER2_STATES.has(state)) {
            if (!this._turnStartUs)
                this._turnStartUs = GLib.get_monotonic_time();
            this._startElapsedTimer();
            if (data.message && !/^Gửi /.test(data.message)) {
                const step = data.message.replace(/^Đang\s+/, '').replace(/…$/, '').trim();
                const short = step.length > 26 ? `${step.slice(0, 25)}…` : step;
                if (short && this._toolSteps[this._toolSteps.length - 1] !== short) {
                    this._toolSteps.push(short);
                    if (this._toolSteps.length > 4)
                        this._toolSteps.shift();
                }
            }
        } else {
            this._stopElapsedTimer();
        }
        this._data = {...data};
        this._state = state;
        this._cancelHideTimer();
        this._render();
        this._show();
    }

    _resetTurn() {
        this._transcript = '';
        this._reply = '';
        this._confirmTitle = '';
        this._respondedId = null;
        this._turnIcon = null;
        this._cardCollapsed = false;
        this._followup = false;
        this._turnStartUs = 0;
        this._toolSteps = [];
        this._stopElapsedTimer();
        if (this._editing) {
            this._editing = false;
            this._editEntry.visible = false;
        }
    }

    _startElapsedTimer() {
        if (this._elapsedTimer)
            return;
        this._elapsedTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000, () => {
            if (!this._shown || !LAYER2_STATES.has(this._state)) {
                this._elapsedTimer = 0;
                return GLib.SOURCE_REMOVE;
            }
            this._render();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _stopElapsedTimer() {
        if (this._elapsedTimer) {
            GLib.source_remove(this._elapsedTimer);
            this._elapsedTimer = 0;
        }
    }

    _elapsedSeconds() {
        if (!this._turnStartUs)
            return 0;
        return Math.floor((GLib.get_monotonic_time() - this._turnStartUs) / 1e6);
    }

    /** Daemon biến mất khỏi bus: thu lại, quên trạng thái của nó. */
    daemonGone() {
        this._daemonState = 'idle';
        this._speaking = false;
        this._endSuppress();
        this.collapse();
    }

    setTranscript(text, final) {
        if (this._suppressTimer)
            return;
        // Lúc hỏi lại, câu nghe được là câu trả lời "đồng ý/huỷ", không phải câu hỏi: giữ câu hỏi.
        if (this._state === 'confirm')
            return;
        // Câu trọn vẹn tới ngoài lúc nghe: daemon vừa mở lượt mới (câu gõ khi đang bận). Xoá chữ của lượt cũ.
        if (final && this._shown && this._state !== 'listening')
            this._resetTurn();
        this._transcript = text;
        if (this._shown)
            this._render();
    }

    setLevel(level) {
        this._animator.setLevel(level);
    }

    /** Daemon đang đọc thành tiếng: quả cầu nhịp theo mức âm của giọng đọc (tín hiệu `Level`). */
    setSpeaking(speaking) {
        this._speaking = speaking;
        if (!speaking)
            this._animator.setLevel(0);
        this._animator.mode = speaking ? Mode.LISTEN : MODE_OF[this._state] ?? Mode.CALM;
        this._muteButton.visible = !!speaking;
    }

    appendReply(text) {
        if (this._suppressTimer)
            return;
        this._reply += text;
        if (this._shown)
            this._render();
    }

    /** Lỗi cục bộ khi không có daemon (bấm phím tắt mà daemon chưa chạy). */
    showLocalError(message) {
        this._apply('error', {message});
        this._scheduleHide(LOCAL_ERROR_MS);
    }

    /** Người dùng đóng (nút đóng, Esc): báo huỷ cho daemon và thu lại ngay. */
    dismiss() {
        this._endSuppress();
        // Chờ daemon về idle (tối đa 3 s) rồi mới nhận trạng thái mới, tránh bật lại vì tín hiệu gửi trễ.
        // Daemon đã idle (đang giữ kết quả cho người đọc) thì Cancel không phát gì: không chờ.
        if (this._daemonState !== 'idle') {
            this._suppressTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 3000, () => {
                this._suppressTimer = 0;
                return GLib.SOURCE_REMOVE;
            });
        }
        this.emit('cancel-requested');
        this.collapse();
    }

    _endSuppress() {
        if (this._suppressTimer) {
            GLib.source_remove(this._suppressTimer);
            this._suppressTimer = 0;
        }
    }

    /** Thu lại ngay, không chờ. */
    collapse() {
        this._cancelHideTimer();
        this._stopElapsedTimer();
        this._pinned = false;
        this._pinButton.remove_style_class_name('islet-action-active');
        this._cardCollapsed = false;
        this._editing = false;
        this._editEntry.visible = false;
        this._state = 'idle';
        this._data = {};
        this._hide();
    }

    /** Giấu tạm (chụp màn hình) mà không đổi trạng thái. */
    setCaptureHidden(hidden) {
        this._captureHidden = hidden;
        for (const a of [this._pill, this._card]) {
            a.remove_transition('opacity');
            a.opacity = hidden ? 0 : 255;
        }
    }

    // ---------- hiển thị ----------

    _isLayer2() {
        return this._data.layer === 2 || LAYER2_STATES.has(this._state) || this._reply.length > 0;
    }

    _render() {
        const s = this._state;
        const d = this._data;

        // Viên thuốc
        let text = d.message || pillText(s, d.agent, this._opts.lang);
        let dim = false;
        if (s === 'listening') {
            if (this._followup && !this._transcript) {
                text = d.message || 'Đang nghe tiếp…';
                dim = true;
            } else {
                text = this._transcript || 'Đang nghe…';
                dim = !this._transcript;
            }
        } else if ((s === 'transcribing' || s === 'executing') && !d.message && this._transcript) {
            text = this._transcript;
        }
        const elapsed = LAYER2_STATES.has(s) ? this._elapsedSeconds() : 0;
        if (elapsed >= 2 && text)
            text = `${text} · ${elapsed}s`;
        this._pillText.text = text;
        if (dim)
            this._pillText.add_style_class_name('islet-dim');
        else
            this._pillText.remove_style_class_name('islet-dim');

        const icon = s === 'done' ? d.icon || this._turnIcon || 'object-select-symbolic'
            : s === 'error' ? d.icon || 'dialog-warning-symbolic' : null;
        this._statusIcon.visible = icon !== null;
        if (icon)
            this._statusIcon.icon_name = icon;
        this._muteButton.visible = this._speaking;
        this._pill.remove_style_class_name('islet-error');
        this._glow.remove_style_class_name('islet-error');
        if (s === 'error') {
            this._pill.add_style_class_name('islet-error');
            this._glow.add_style_class_name('islet-error');
        }
        this._orb.setError(s === 'error');
        this._animator.mode = this._speaking ? Mode.LISTEN : MODE_OF[s] ?? Mode.CALM;

        // Thẻ
        const layer2 = this._isLayer2();
        const confirm = s === 'confirm';
        const waiting = s === 'thinking' && layer2;
        const errorDetail = s === 'error' && (d.detail || this._reply);
        const hasCardContent = confirm || waiting || this._reply.length > 0 || errorDetail || this._editing;
        const wantCard = hasCardContent && !this._cardCollapsed;
        this._expandButton.visible = hasCardContent && this._cardCollapsed;

        // Xác nhận lớp 1 (lệnh hệ thống): daemon để câu người dùng nói trong `detail`; hiện như câu hỏi, không như mã.
        const spoken = confirm && d.layer !== 2 ? d.transcript || d.detail || '' : '';
        const query = spoken || (layer2 ? this._transcript : '');
        this._query.visible = query.length > 0 && !this._editing;
        this._query.text = query ? `“${query}”` : '';
        this._copyButton.visible = this._reply.length > 0 && !confirm;
        this._followupButton.visible = RESULT_STATES.has(s) && !confirm;
        this._cardActions.visible = !confirm && !this._editing;
        this._cardHeader.visible = this._query.visible || this._cardActions.visible;

        if (this._toolSteps.length > 0 && LAYER2_STATES.has(s)) {
            const trail = this._toolSteps.join(' → ');
            this._activityLabel.text = elapsed >= 2 ? `${trail} · ${elapsed}s` : trail;
            this._activityLabel.visible = true;
        } else {
            this._activityLabel.visible = false;
        }

        this._replyScroll.visible = this._reply.length > 0;
        if (this._reply.length > 0) {
            const markup = markdownToPango(this._reply, this._light);
            this._replyLabel.clutter_text.set_markup(`<span line_height="1.35">${markup}</span>`);
        } else {
            this._replyLabel.text = '';
        }

        this._setDots(waiting || (s === 'answering' && this._reply.length === 0));

        this._confirmLabel.visible = confirm && this._confirmTitle.length > 0;
        this._confirmLabel.text = this._confirmTitle;
        const detail = (confirm && !spoken) || s === 'error' ? d.detail ?? '' : '';
        this._detail.visible = detail.length > 0;
        this._detail.text = detail;
        const hint = confirm && d.message && d.message !== this._confirmTitle ? d.message : '';
        this._hint.visible = hint.length > 0;
        this._hint.text = hint;
        this._buttons.visible = confirm;
        // Đã trả lời câu hỏi này thì khoá nút, kể cả khi daemon gửi lại confirm để cập nhật lời nhắc.
        this._allowButton.reactive = this._denyButton.reactive =
            confirm && this._respondedId !== (d.request_id ?? '');

        this._wantCard = !!wantCard;
        this._queueLayout();
    }

    _setDots(on) {
        if (on === this._dots.visible)
            return;
        this._dots.visible = on;
        this._dots.get_children().forEach((dot, i) => {
            dot.remove_all_transitions();
            dot.opacity = 255;
            if (on) {
                dot.opacity = 70;
                dot.ease({
                    opacity: 255,
                    delay: i * 160,
                    duration: 480,
                    mode: Clutter.AnimationMode.EASE_IN_OUT_SINE,
                    autoReverse: true,
                    repeatCount: -1,
                });
            }
        });
    }

    _monitor() {
        return Main.layoutManager.primaryMonitor;
    }

    _scale() {
        return St.ThemeContext.get_for_stage(global.stage).scale_factor;
    }

    /** Mép dưới thanh trên cùng so với mép trên màn hình chính; 0 khi thanh ẩn hoặc không nằm ở trên. */
    _panelBottom(mon) {
        const box = Main.layoutManager.panelBox;
        if (!box.visible || mon.inFullscreen || box.y > mon.y + 1)
            return 0;
        return box.y + box.height - mon.y;
    }

    _pillGeometry() {
        const mon = this._monitor();
        const w = Math.min(cssLength(this._pill, '-islet-pill-width', 510),
            mon.width * cssDouble(this._pill, '-islet-pill-max-fraction', 0.6));
        const h = cssLength(this._pill, '-islet-pill-height', 70);
        const x = mon.x + Math.round((mon.width - w) / 2);
        const y = mon.y + this._panelBottom(mon) + Math.round(this._opts.topOffset * this._scale());
        return {x, y, w: Math.round(w), h: Math.round(h)};
    }

    _cardGeometry(pill) {
        const mon = this._monitor();
        const w = Math.round(Math.min(cssLength(this._card, '-islet-card-width', 720),
            mon.width * cssDouble(this._card, '-islet-card-max-fraction', 0.9)));
        const x = mon.x + Math.round((mon.width - w) / 2);
        const y = pill.y + pill.h + Math.round(cssLength(this._card, '-islet-card-gap', 10));
        const maxH = Math.min(cssLength(this._card, '-islet-card-max-height', 640),
            (mon.y + mon.height - y) * cssDouble(this._card, '-islet-card-max-fraction-height', 0.8));
        return {x, y, w, maxH};
    }

    _queueLayout() {
        if (this._layoutQueued)
            return;
        const laters = global.compositor.get_laters();
        this._layoutQueued = laters.add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._layoutQueued = 0;
            this._relayout(true);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Đặt lại vị trí, kích thước thẻ theo nội dung hiện tại. */
    _relayout(animate) {
        if (!this._monitor())
            return;
        const pill = this._pillGeometry();
        if (this._shown && !this._pill.get_transition('width')) {
            this._pill.set_position(pill.x, pill.y);
            this._pill.set_size(pill.w, pill.h);
        }
        this._pill.childWidth = pill.w - chrome(this._pill).h;

        if (!this._shown || !this._wantCard) {
            this._hideCard();
            return;
        }
        ensureStyleDeep(this._card);
        const g = this._cardGeometry(pill);
        const frame = chrome(this._card);
        const inner = chrome(this._cardBox);
        const innerW = g.w - frame.h;
        this._card.childWidth = innerW;

        // Chiều cao vùng trả lời: tự nhiên, nhưng không vượt quá chỗ còn lại; vượt thì cuộn.
        this._replyScroll.height = -1;
        if (this._replyScroll.visible) {
            const others = this._cardBox.get_children()
                .filter(c => c.visible && c !== this._replyScroll)
                .reduce((sum, c) => sum + c.get_preferred_height(innerW - inner.h)[1], 0);
            const spacing = this._cardBox.get_theme_node().get_length('spacing') *
                Math.max(0, this._cardBox.get_children().filter(c => c.visible).length - 1);
            const [, natReply] = this._replyBox.get_preferred_height(innerW - inner.h);
            const room = g.maxH - frame.v - inner.v - others - spacing;
            this._replyScroll.height = Math.max(40, Math.min(natReply, room));
        }
        const [, natInner] = this._cardBox.get_preferred_height(innerW);
        const h = Math.min(g.maxH, natInner + frame.v);

        if (!this._cardShown) {
            this._cardShown = true;
            this._card.remove_all_transitions();
            this._card.set_position(g.x, g.y);
            this._card.set_size(g.w, h);
            this._card.visible = true;
            this._card.opacity = 0;
            this._card.translation_y = -10;
            this._card.ease({
                opacity: this._captureHidden ? 0 : 255,
                translation_y: 0,
                duration: 200,
                mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
            });
            return;
        }
        this._card.set_position(g.x, g.y);
        this._card.width = g.w;
        if (animate) {
            this._card.ease({height: h, duration: 180, mode: Clutter.AnimationMode.EASE_OUT_QUINT});
        } else {
            this._card.remove_transition('height');
            this._card.height = h;
        }
    }

    _show() {
        if (this._shown) {
            this._animator.start();
            return;
        }
        this._shown = true;
        const g = this._pillGeometry();
        const p = this._pill;
        p.remove_all_transitions();
        this._pillInner.remove_all_transitions();
        p.clip_to_allocation = true;
        p.childWidth = g.w - chrome(p).h;
        // Bắt đầu là một chấm tròn phía trên mép màn hình, rơi xuống rồi nở thành viên thuốc.
        p.set_position(g.x + Math.round((g.w - g.h) / 2), g.y);
        p.set_size(g.h, g.h);
        p.translation_y = -(g.h + g.y - this._monitor().y + 8);
        p.opacity = 0;
        p.scale_x = p.scale_y = 0.8;
        this._pillInner.opacity = 0;
        p.visible = true;
        this._animator.start();
        // Rơi xuống có nảy nhẹ (BACK). Độ mờ là số 0..255 nên không dùng BACK cho nó: vượt 255 sẽ tràn số, chớp mờ.
        p.ease({
            translation_y: 0,
            scale_x: 1,
            scale_y: 1,
            duration: 340,
            mode: Clutter.AnimationMode.EASE_OUT_BACK,
        });
        p.ease({
            opacity: this._captureHidden ? 0 : 255,
            duration: 200,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
        });
        p.ease({
            x: g.x,
            width: g.w,
            delay: 120,
            duration: 420,
            mode: Clutter.AnimationMode.EASE_OUT_QUINT,
            onStopped: isFinished => {
                if (isFinished && this._shown)
                    p.clip_to_allocation = false;
            },
        });
        this._pillInner.ease({
            opacity: 255,
            delay: 260,
            duration: 220,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
        });
        this.emit('visibility-changed', true);
    }

    _hide() {
        if (!this._shown)
            return;
        this._shown = false;
        this._wantCard = false;
        this._hideCard();
        const g = this._pillGeometry();
        const p = this._pill;
        p.clip_to_allocation = true;
        this._pillInner.ease({opacity: 0, duration: 120, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        p.ease({
            x: g.x + Math.round((g.w - g.h) / 2),
            width: g.h,
            duration: 260,
            mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD,
        });
        p.ease({
            translation_y: -(g.h + g.y - this._monitor().y + 8),
            opacity: 0,
            scale_x: 0.8,
            scale_y: 0.8,
            delay: 160,
            duration: 240,
            mode: Clutter.AnimationMode.EASE_IN_CUBIC,
            onStopped: isFinished => {
                if (!isFinished || this._shown)
                    return;
                p.visible = false;
                this._animator.stop();
                this._setDots(false);
                this._reply = '';
                this._transcript = '';
            },
        });
        this.emit('visibility-changed', false);
    }

    _hideCard() {
        if (!this._cardShown)
            return;
        this._cardShown = false;
        const c = this._card;
        c.ease({
            opacity: 0,
            translation_y: -10,
            duration: 160,
            mode: Clutter.AnimationMode.EASE_IN_QUAD,
            onStopped: isFinished => {
                if (isFinished && !this._cardShown)
                    c.visible = false;
            },
        });
    }

    // ---------- tự thu ----------

    _onIdle() {
        if (!this._shown)
            return;
        // Người dùng đang rê chuột lên để đọc, đang ghim hoặc đang sửa câu: giữ thêm, kiểm lại sau.
        if (this._hovered() || this._pinned || this._editing) {
            this._scheduleHide(HOVER_RECHECK_MS);
            return;
        }
        this.collapse();
    }

    _hovered() {
        return this._pill.hover || this._card.hover;
    }

    _scheduleHide(ms) {
        this._cancelHideTimer();
        this._hideTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._hideTimer = 0;
            if (this._hovered() || this._pinned || this._editing) {
                this._scheduleHide(HOVER_RECHECK_MS);
                return GLib.SOURCE_REMOVE;
            }
            this.collapse();
            return GLib.SOURCE_REMOVE;
        });
    }

    _cancelHideTimer() {
        if (this._hideTimer) {
            GLib.source_remove(this._hideTimer);
            this._hideTimer = 0;
        }
    }

    _respond(choice) {
        const id = this._data.request_id ?? '';
        this._respondedId = id;
        this._allowButton.reactive = this._denyButton.reactive = false;
        this.emit('respond', id, choice);
    }

    destroy() {
        this._cancelHideTimer();
        this._stopElapsedTimer();
        if (this._copyResetTimer) {
            GLib.source_remove(this._copyResetTimer);
            this._copyResetTimer = 0;
        }
        this._endSuppress();
        if (this._layoutQueued) {
            global.compositor.get_laters().remove(this._layoutQueued);
            this._layoutQueued = 0;
        }
        Main.layoutManager.disconnect(this._monitorsId);
        global.display.disconnect(this._fullscreenId);
        this._animator.destroy();
        this._pill.destroy();
        this._card.destroy();
        this.disconnectAll();
    }
}
