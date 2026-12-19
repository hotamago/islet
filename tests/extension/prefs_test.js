// Bộ kiểm cửa sổ cài đặt Islet: dựng ba trang trong một Adw.PreferencesWindow, nối tới daemon giả
// (tests/extension/fake_settings_daemon.py) qua SettingsClient thật, điều khiển bằng mã và ghi kết quả.
// Chạy bởi tests/extension/run-headless.sh --prefs trong phiên GNOME ẩn, không chạy tay.

import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk';

import {SettingsClient, DAEMON_NAME} from '../../extension/prefs/client.js';
import {AgentPage} from '../../extension/prefs/agentPage.js';
import {WakePage} from '../../extension/prefs/wakePage.js';
import {AppearancePage} from '../../extension/prefs/appearancePage.js';

const HERE = GLib.filename_from_uri(import.meta.url)[0];
const REPO = GLib.getenv('ISLET_REPO') ??
    GLib.path_get_dirname(GLib.path_get_dirname(GLib.path_get_dirname(HERE)));
const OUT = GLib.getenv('PROBE_OUT') ?? `${REPO}/target/extension-prefs`;
const SCHEMA_ID = 'org.gnome.shell.extensions.islet';
const DAEMON = `${REPO}/tests/extension/fake_settings_daemon.py`;
const CALLS = `${OUT}/settings-calls.jsonl`;

function sleep(ms) {
    return new Promise(resolve => {
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            resolve();
            return GLib.SOURCE_REMOVE;
        });
    });
}

async function waitFor(predicate, timeout = 5000, interval = 50) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
        if (await predicate())
            return true;
        await sleep(interval);
    }
    return false;
}

function readCalls() {
    try {
        const [, bytes] = GLib.file_get_contents(CALLS);
        return new TextDecoder().decode(bytes).split('\n').filter(Boolean).map(line => JSON.parse(line));
    } catch (e) {
        return [];
    }
}

function callsSince(count, method) {
    const calls = readCalls().slice(count);
    return method ? calls.filter(call => call.method === method) : calls;
}

function nameHasOwner(name) {
    const reply = Gio.DBus.session.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus',
        'org.freedesktop.DBus', 'NameHasOwner',
        GLib.Variant.new_tuple([GLib.Variant.new_string(name)]),
        GLib.VariantType.new('(b)'), Gio.DBusCallFlags.NONE, -1, null);
    return reply.deepUnpack()[0];
}

function ensureSchemaDir() {
    if (GLib.getenv('GSETTINGS_SCHEMA_DIR'))
        return;
    const dir = GLib.dir_make_tmp('islet-schemas-XXXXXX');
    const src = Gio.File.new_for_path(`${REPO}/extension/schemas`);
    const enumerator = src.enumerate_children('standard::name', Gio.FileQueryInfoFlags.NONE, null);
    let info;
    while ((info = enumerator.next_file(null)) !== null) {
        const name = info.get_name();
        if (!name.endsWith('.gschema.xml'))
            continue;
        src.get_child(name).copy(Gio.File.new_for_path(`${dir}/${name}`),
            Gio.FileCopyFlags.OVERWRITE, null, null);
    }
    const proc = Gio.Subprocess.new(['glib-compile-schemas', dir],
        Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_SILENCE);
    proc.wait(null);
    GLib.setenv('GSETTINGS_SCHEMA_DIR', dir, true);
}

function spawnDaemon() {
    const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.STDERR_MERGE});
    launcher.set_stdout_file_path(`${OUT}/fake-settings-daemon.out`);
    return launcher.spawnv(['python3', '-I', DAEMON, OUT]);
}

function saveWidgetPng(widget, path) {
    const paintable = new Gtk.WidgetPaintable({widget});
    const width = paintable.get_intrinsic_width();
    const height = paintable.get_intrinsic_height();
    if (width <= 0 || height <= 0)
        throw new Error('widget chưa có kích thước');
    const snapshot = new Gtk.Snapshot();
    paintable.snapshot(snapshot, width, height);
    const node = snapshot.to_node();
    if (!node)
        throw new Error('không có render node');
    const native = widget.get_native();
    if (!native)
        throw new Error('widget chưa realized');
    const texture = native.get_renderer().render_texture(node, null);
    if (!texture.save_to_png(path))
        throw new Error('save_to_png lỗi');
}

function saveShellScreenshot(path) {
    const reply = Gio.DBus.session.call_sync('org.gnome.Shell.Screenshot', '/org/gnome/Shell/Screenshot',
        'org.gnome.Shell.Screenshot', 'Screenshot',
        GLib.Variant.new_tuple([
            GLib.Variant.new_boolean(false),
            GLib.Variant.new_boolean(false),
            GLib.Variant.new_string(path),
        ]),
        GLib.VariantType.new('(bs)'), Gio.DBusCallFlags.NONE, -1, null);
    const [ok] = reply.deepUnpack();
    if (!ok)
        throw new Error('shell screenshot lỗi');
}

async function savePagePng(window, page, name, focus = null) {
    window.set_visible_page(page);
    await sleep(400);
    if (focus) {
        focus.grab_focus();
        await sleep(300);
    }
    const path = `${OUT}/${name}.png`;
    try {
        saveWidgetPng(window, path);
        return path;
    } catch (e) {
        try {
            saveShellScreenshot(path);
            return path;
        } catch (e2) {
            console.warn(`Không lưu được ảnh ${name}: ${e.message} / ${e2.message}`);
            return null;
        }
    }
}

async function main() {
    GLib.mkdir_with_parents(OUT, 0o755);
    try {
        Gio.File.new_for_path(CALLS).delete(null);
    } catch (e) {
        // chưa có file
    }
    ensureSchemaDir();

    const checks = [];
    const check = (name, ok, info = '') => {
        checks.push(`${ok ? 'PASS' : 'FAIL'}  ${name}  ${ok ? '' : info}`.trimEnd());
    };

    let daemon = null;
    let client = null;
    let window = null;
    try {
        daemon = spawnDaemon();
        check('daemon giả lên', await waitFor(() => nameHasOwner(DAEMON_NAME), 10000));

        const settings = new Gio.Settings({schema_id: SCHEMA_ID});
        client = new SettingsClient();
        const agentPage = new AgentPage(client);
        const wakePage = new WakePage(client);
        const appearancePage = new AppearancePage(settings);

        window = new Adw.PreferencesWindow();
        window.add(agentPage);
        window.add(wakePage);
        window.add(appearancePage);
        wakePage.attachWindow(window);
        window.set_default_size(760, 680);
        window.present();
        await waitFor(() => window.get_mapped(), 5000);

        const initial = await waitFor(() => {
            const calls = readCalls();
            return ['ListAgents', 'GetAgent', 'AgentOptions', 'ListSessions', 'GetWake', 'CheckKeywords']
                .every(method => calls.some(call => call.method === method));
        }, 10000);
        check('mở xong gọi đủ ListAgents, GetAgent, AgentOptions, ListSessions, GetWake, CheckKeywords',
            initial, readCalls().map(call => call.method).join(','));

        check('hiện 15 phiên đầu và dòng Xem thêm',
            agentPage._sessionRows.length === 15 && agentPage.moreRow.visible,
            `${agentPage._sessionRows.length}/${agentPage.moreRow.visible}`);
        check('custom_model = true thì có ô tên model khác', agentPage.customModelRow.visible);
        agentPage.moreRow.emit('activated');
        await sleep(200);
        check('bấm Xem thêm hiện hết phiên', agentPage._sessionRows.length === 18,
            agentPage._sessionRows.length);

        await savePagePng(window, agentPage, 'prefs-agent');

        // --- trang Trợ lý ---
        const ompIndex = agentPage._agents.findIndex(agent => agent.id === 'omp');
        let count = readCalls().length;
        agentPage.agentRow.set_selected(ompIndex);
        await waitFor(() => callsSince(count, 'SetAgent').length > 0, 5000);
        let call = callsSince(count, 'SetAgent')[0];
        check('đổi agent gọi SetAgent({agent: omp})', call?.args?.[0]?.agent === 'omp', JSON.stringify(call));
        await waitFor(() => agentPage._agent?.agent === 'omp', 5000);
        check('đổi agent xong tải lại model và phiên',
            callsSince(count, 'AgentOptions').length > 0 && callsSince(count, 'ListSessions').length > 0);
        check('custom_model = false thì ẩn ô tên model khác', !agentPage.customModelRow.visible);

        count = readCalls().length;
        agentPage.modelRow.set_selected(1);
        await waitFor(() => callsSince(count, 'SetAgent').length > 0, 5000);
        call = callsSince(count, 'SetAgent')[0];
        check('đổi model gọi SetAgent({model})', call?.args?.[0]?.model === 'sonnet', JSON.stringify(call));

        count = readCalls().length;
        agentPage.effortRow.set_selected(2);
        await waitFor(() => callsSince(count, 'SetAgent').length > 0, 5000);
        call = callsSince(count, 'SetAgent')[0];
        check('đổi effort gọi SetAgent({effort})', call?.args?.[0]?.effort === 'medium', JSON.stringify(call));

        count = readCalls().length;
        const sessionId = agentPage._sessionRows[1].id;
        agentPage._sessionRows[1].row.emit('activated');
        await waitFor(() => callsSince(count, 'SetAgent').length > 0, 5000);
        call = callsSince(count, 'SetAgent')[0];
        check('chọn phiên gọi SetAgent({session: id})', call?.args?.[0]?.session === sessionId, JSON.stringify(call));

        count = readCalls().length;
        agentPage.newSessionRow.emit('activated');
        await waitFor(() => callsSince(count, 'SetAgent').length > 0, 5000);
        call = callsSince(count, 'SetAgent')[0];
        check('phiên mới gọi SetAgent({session: new})', call?.args?.[0]?.session === 'new', JSON.stringify(call));

        const agyIndex = agentPage._agents.findIndex(agent => agent.id === 'agy');
        count = readCalls().length;
        agentPage.agentRow.set_selected(agyIndex);
        await sleep(500);
        check('chọn agent không dùng được thì không gọi SetAgent',
            callsSince(count, 'SetAgent').length === 0, JSON.stringify(callsSince(count, 'SetAgent')));
        check('chọn agent không dùng được thì trả lựa chọn về agent cũ',
            agentPage.agentRow.get_selected() ===
                agentPage._agents.findIndex(agent => agent.id === agentPage._agent?.agent));

        // --- trang Từ đánh thức ---
        await sleep(2200);  // chờ toast của bước chọn agent không dùng được tan
        await savePagePng(window, wakePage, 'prefs-wake');

        count = readCalls().length;
        wakePage.addEntry.set_text('HEY TEST');
        wakePage.addEntry.emit('apply');
        await waitFor(() => callsSince(count, 'CheckKeywords').length > 0, 5000);
        check('thêm cách viết hợp lệ thì nút Lưu bật', wakePage.saveButton.sensitive);

        count = readCalls().length;
        wakePage.saveButton.emit('clicked');
        await waitFor(() => callsSince(count, 'SetWake').length > 0, 5000);
        call = callsSince(count, 'SetWake')[0];
        check('Lưu gọi SetWake đúng danh sách và ngưỡng',
            call?.args?.[0]?.keywords?.includes('HEY TEST') && Math.abs(call.args[0].threshold - 0.3) < 1e-9,
            JSON.stringify(call));

        count = readCalls().length;
        wakePage.addEntry.set_text('hey 123');
        wakePage.addEntry.emit('apply');
        await waitFor(() => callsSince(count, 'CheckKeywords').length > 0, 5000);
        check('thêm cách viết lỗi thì nút Lưu khoá', !wakePage.saveButton.sensitive);

        const badRow = wakePage._keywordRows.find(row => row.keyword === 'HEY 123');
        count = readCalls().length;
        badRow.remove.emit('clicked');
        await waitFor(() => callsSince(count, 'CheckKeywords').length > 0, 5000);
        check('xoá cách viết lỗi thì nút Lưu bật lại', wakePage.saveButton.sensitive);

        count = readCalls().length;
        wakePage.testToggle.emit('clicked');
        await waitFor(() => callsSince(count, 'StartWakeTest').length > 0, 5000);
        call = callsSince(count, 'StartWakeTest')[0];
        check('nghe thử gửi danh sách đang sửa và ngưỡng',
            JSON.stringify(call?.args?.[0]?.keywords) === JSON.stringify(wakePage._keywords) &&
                Math.abs(call.args[0].threshold - wakePage._threshold) < 1e-9,
            JSON.stringify(call));

        await waitFor(() => wakePage._heardRows.length > 0, 5000);
        await waitFor(() => wakePage._heardRows[0]?.hitLabels?.length > 0, 5000);
        const heard = wakePage._heardRows[0];
        check('câu nghe được hiện ra', heard?.text === 'HEY NECK O', heard?.text);
        check('câu nghe được có nhãn bắt được',
            heard?.hitLabels?.[0]?.get_text() === 'Bắt được: HEY NECK', heard?.hitLabels?.[0]?.get_text());
        await sleep(1500);  // chờ toast "Đã lưu" tan trước khi chụp
        await savePagePng(window, wakePage, 'prefs-wake-test', heard.row);

        count = readCalls().length;
        heard.addButton.emit('clicked');
        await waitFor(() => callsSince(count, 'CheckKeywords').length > 0, 5000);
        check('bấm Thêm thêm câu nghe được thành cách viết', wakePage._keywords.includes('HEY NECK O'));

        count = readCalls().length;
        wakePage.testToggle.emit('clicked');
        await waitFor(() => callsSince(count, 'StopWakeTest').length > 0, 5000);
        check('dừng nghe thử gọi StopWakeTest', callsSince(count, 'StopWakeTest').length > 0);

        // --- daemon thoát rồi chạy lại ---
        daemon.force_exit();
        await waitFor(() => !nameHasOwner(DAEMON_NAME), 5000);
        await waitFor(() => agentPage.banner.revealed, 5000);
        check('daemon thoát thì banner hiện', agentPage.banner.revealed);
        check('daemon thoát thì các nhóm bị khoá', !agentPage.agentGroup.sensitive);

        daemon = spawnDaemon();
        await waitFor(() => nameHasOwner(DAEMON_NAME), 10000);
        await waitFor(() => !agentPage.banner.revealed, 10000);
        check('daemon chạy lại thì banner ẩn', !agentPage.banner.revealed);

        // --- trang Giao diện ---
        await savePagePng(window, appearancePage, 'prefs-appearance');
        appearancePage.themeRow.set_selected(1);
        await sleep(200);
        check('trang giao diện ghi theme', settings.get_string('theme') === 'dark',
            settings.get_string('theme'));
        appearancePage.offsetRow.set_value(42);
        await sleep(200);
        check('trang giao diện ghi top-offset', settings.get_int('top-offset') === 42,
            settings.get_int('top-offset'));
        appearancePage.shortcutRow.set_text('<Super><Alt>i');
        appearancePage.shortcutRow.emit('apply');
        await sleep(200);
        check('trang giao diện ghi phím tắt',
            JSON.stringify(settings.get_strv('activate-shortcut')) === JSON.stringify(['<Super><Alt>i']),
            JSON.stringify(settings.get_strv('activate-shortcut')));
        appearancePage.shortcutRow.set_text('không phải phím tắt');
        appearancePage.shortcutRow.emit('apply');
        await sleep(200);
        check('phím tắt sai thì không lưu',
            JSON.stringify(settings.get_strv('activate-shortcut')) === JSON.stringify(['<Super><Alt>i']),
            JSON.stringify(settings.get_strv('activate-shortcut')));
    } catch (e) {
        check('kịch bản chạy hết', false, `${e}\n${e.stack}`);
    } finally {
        const failed = checks.filter(line => line.startsWith('FAIL')).length;
        checks.push(`TỔNG: ${checks.length - failed}/${checks.length} đạt`);
        GLib.file_set_contents(`${OUT}/checks.txt`, checks.join('\n') + '\n');
        try {
            client?.destroy();
        } catch (e) {
            // bỏ qua
        }
        try {
            window?.destroy();
        } catch (e) {
            // bỏ qua
        }
        try {
            daemon?.force_exit();
        } catch (e) {
            // bỏ qua
        }
    }
}

Adw.init();
const loop = GLib.MainLoop.new(null, false);
main().then(() => loop.quit()).catch(e => {
    try {
        GLib.file_set_contents(`${OUT}/prefs-test-error.txt`, `${e}\n${e.stack}\n`);
    } catch (e2) {
        // bỏ qua
    }
    loop.quit();
});
loop.run();
