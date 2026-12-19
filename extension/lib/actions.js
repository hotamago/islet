// Các hành động chỉ shell làm được, gọi qua Run(action, args) của io.github.hotamago.Islet.Shell1.
// Mỗi hàm trả {ok, message?, path?}. Lỗi người dùng (không thấy app, không có cửa sổ) trả ok=false
// kèm message; lỗi lập trình thì ném ra để service trả lỗi D-Bus.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {captureScreenshot} from 'resource:///org/gnome/shell/ui/screenshot.js';

Gio._promisify(Shell.Screenshot.prototype, 'screenshot_stage_to_content');

/** Chuẩn hoá để so tên app: chữ thường, bỏ dấu tiếng Việt, gộp khoảng trắng. */
export function normalize(text) {
    return (text ?? '')
        .normalize('NFD')
        .replace(/\p{M}/gu, '')
        .replace(/đ/g, 'd').replace(/Đ/g, 'D')
        .toLowerCase()
        .replace(/[^\p{L}\p{N}]+/gu, ' ')
        .trim();
}

/** Danh sách app hiện trong lưới app: [[id desktop, tên], ...]. */
export function listApps() {
    return Shell.AppSystem.get_default().get_installed()
        .filter(info => info.should_show())
        .map(info => [info.get_id(), info.get_name()])
        .sort((a, b) => a[1].localeCompare(b[1]));
}

/**
 * Tìm app theo id desktop hoặc tên. Thử id chính xác, rồi tìm kiếm của GNOME,
 * rồi so tên đã bỏ dấu (để "tệp" khớp "Tệp", "trinh duyet" khớp "Trình duyệt").
 */
export function findApp(query) {
    const appSys = Shell.AppSystem.get_default();
    const q = `${query ?? ''}`.trim();
    if (!q)
        return null;

    for (const id of [q, `${q}.desktop`]) {
        const app = appSys.lookup_app(id);
        if (app)
            return app;
    }

    const nq = normalize(q);
    const candidates = appSys.get_installed().filter(info => info.should_show());
    const score = info => {
        const fields = [info.get_name(), info.get_display_name?.(), info.get_executable(),
            info.get_id()?.replace(/\.desktop$/, ''), ...(info.get_keywords?.() ?? [])]
            .filter(Boolean).map(normalize);
        if (fields.some(f => f === nq))
            return 3;
        if (fields.some(f => f.startsWith(nq)))
            return 2;
        if (fields.some(f => f.includes(nq)))
            return 1;
        return 0;
    };
    let best = null;
    let bestScore = 0;
    for (const info of candidates) {
        const s = score(info);
        if (s > bestScore) {
            best = info;
            bestScore = s;
        }
    }
    if (best)
        return appSys.lookup_app(best.get_id());

    // Cuối cùng dùng tìm kiếm của GNOME (khớp cả từ khoá, tên chung).
    for (const group of Shell.AppSystem.search(q)) {
        for (const id of group) {
            const app = appSys.lookup_app(id);
            if (app)
                return app;
        }
    }
    return null;
}

/** Tham số từ daemon có thể là boolean hoặc chuỗi (thay slot trong YAML): "true", "1", "yes"… */
function toBool(v, fallback) {
    if (v === undefined || v === null || v === '')
        return fallback;
    if (typeof v === 'boolean')
        return v;
    return ['true', '1', 'yes', 'on'].includes(`${v}`.trim().toLowerCase());
}

function nextFrame() {
    return new Promise(resolve => {
        const laters = global.compositor.get_laters();
        laters.add(Meta.LaterType.BEFORE_REDRAW, () => {
            resolve();
            return GLib.SOURCE_REMOVE;
        });
        global.stage.queue_redraw();
    });
}

/**
 * Tạo bộ hành động. `hideIsland(hidden)` giấu hòn đảo tạm thời để không lọt vào ảnh chụp.
 */
export function createActions({hideIsland}) {
    async function screenshot({mode = 'screen'}) {
        if (mode === 'area') {
            await Main.screenshotUI.open();
            return {ok: true, message: 'Đã mở công cụ chụp'};
        }
        if (mode === 'window') {
            const win = global.display.focus_window;
            if (!win)
                return {ok: false, message: 'Không có cửa sổ nào đang được chọn'};
            const actor = win.get_compositor_private();
            const content = actor.paint_to_content(null);
            const file = await captureScreenshot(content.get_texture(), null, 1, null);
            return {ok: true, message: 'Đã chụp cửa sổ', path: file?.get_path() ?? ''};
        }
        if (mode !== 'screen')
            return {ok: false, message: `Chế độ chụp không hợp lệ: ${mode}`};

        hideIsland(true);
        try {
            await nextFrame();
            const shooter = new Shell.Screenshot();
            const [content] = await shooter.screenshot_stage_to_content();
            const file = await captureScreenshot(content.get_texture(), null, 1, null);
            return {ok: true, message: 'Đã chụp màn hình', path: file?.get_path() ?? ''};
        } finally {
            hideIsland(false);
        }
    }

    function switchWindow({target = 'next'}) {
        const ws = global.workspace_manager.get_active_workspace();
        const windows = global.display.get_tab_list(Meta.TabList.NORMAL, ws);
        if (windows.length < 2)
            return {ok: false, message: 'Không có cửa sổ khác để chuyển'};
        let win;
        if (target === 'next')
            win = windows[1];
        else if (target === 'previous')
            win = windows[windows.length - 1];
        else
            return {ok: false, message: `Hướng chuyển không hợp lệ: ${target}`};
        Main.activateWindow(win);
        return {ok: true, message: win.get_title() ?? 'Đã chuyển cửa sổ'};
    }

    function focusApp({app: query}) {
        const app = findApp(query);
        if (!app)
            return {ok: false, message: `Không tìm thấy ứng dụng “${query ?? ''}”`};
        app.activate();
        return {ok: true, message: app.get_name()};
    }

    function launchApp({app: query}) {
        const app = findApp(query);
        if (!app)
            return {ok: false, message: `Không tìm thấy ứng dụng “${query ?? ''}”`};
        if (app.state === Shell.AppState.STOPPED || !app.can_open_new_window())
            app.activate();
        else
            app.open_new_window(-1);
        return {ok: true, message: `Đang mở ${app.get_name()}`};
    }

    function windowOp({op}) {
        const win = global.display.focus_window;
        if (!win)
            return {ok: false, message: 'Không có cửa sổ nào đang được chọn'};
        const time = global.get_current_time();
        switch (op) {
        case 'close':
            win.delete(time);
            return {ok: true, message: 'Đã đóng cửa sổ'};
        case 'minimize':
            if (!win.can_minimize())
                return {ok: false, message: 'Cửa sổ này không thu nhỏ được'};
            win.minimize();
            return {ok: true, message: 'Đã thu nhỏ'};
        case 'maximize':
            if (!win.can_maximize())
                return {ok: false, message: 'Cửa sổ này không phóng to được'};
            win.maximize();
            return {ok: true, message: 'Đã phóng to'};
        case 'unmaximize':
            win.unmaximize();
            return {ok: true, message: 'Đã thu về'};
        case 'fullscreen':
            if (win.is_fullscreen())
                win.unmake_fullscreen();
            else
                win.make_fullscreen();
            return {ok: true, message: win.is_fullscreen() ? 'Đã toàn màn hình' : 'Đã thoát toàn màn hình'};
        default:
            return {ok: false, message: `Thao tác cửa sổ không hợp lệ: ${op}`};
        }
    }

    function workspace({target = 'next'}) {
        const wm = global.workspace_manager;
        const active = wm.get_active_workspace();
        let ws;
        if (target === 'next' || target === 'previous') {
            const dir = target === 'next' ? Meta.MotionDirection.RIGHT : Meta.MotionDirection.LEFT;
            ws = active.get_neighbor(dir);
            if (ws === active)
                return {ok: false, message: target === 'next' ? 'Đã ở workspace cuối' : 'Đã ở workspace đầu'};
        } else {
            const n = Number.parseInt(`${target}`, 10);
            if (!Number.isInteger(n) || n < 1 || n > wm.get_n_workspaces())
                return {ok: false, message: `Không có workspace ${target}`};
            ws = wm.get_workspace_by_index(n - 1);
        }
        ws.activate(global.get_current_time());
        return {ok: true, message: `Workspace ${ws.index() + 1}`};
    }

    function overview({show}) {
        if (toBool(show, true))
            Main.overview.show();
        else
            Main.overview.hide();
        return {ok: true};
    }

    function showApps() {
        Main.overview.showApps();
        return {ok: true};
    }

    return new Map([
        ['screenshot', screenshot],
        ['switch-window', switchWindow],
        ['focus-app', focusApp],
        ['launch-app', launchApp],
        ['window', windowOp],
        ['workspace', workspace],
        ['overview', overview],
        ['show-apps', showApps],
    ]);
}
