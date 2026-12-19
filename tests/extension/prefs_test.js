// Bộ kiểm cửa sổ cài đặt Islet: dựng ba trang trong một Adw.PreferencesWindow, nối tới daemon giả
// (tests/extension/fake_settings_daemon.py) qua SettingsClient thật, điều khiển bằng mã và ghi kết quả.
// Chạy bởi tests/extension/run-headless.sh --prefs trong phiên GNOME ẩn, không chạy tay.

import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk';

import {resolveLang, tr} from '../../extension/lib/i18n.js';
import {SettingsClient, DAEMON_NAME} from '../../extension/prefs/client.js';
import {AboutPage} from '../../extension/prefs/aboutPage.js';
import {AgentPage} from '../../extension/prefs/agentPage.js';
import {SpeechPage} from '../../extension/prefs/speechPage.js';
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

function spawnDaemon(env = null) {
    const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.STDERR_MERGE});
    launcher.set_stdout_file_path(`${OUT}/fake-settings-daemon.out`);
    if (env) {
        for (const [key, value] of Object.entries(env))
            launcher.setenv(key, value, true);
    }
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
        const initLang = resolveLang(settings.get_string('language'));
        let pages = [];
        const applyLanguage = lang => {
            window.set_title(tr(lang, 'prefs_window_title'));
            for (const page of pages) {
                if (typeof page.setLanguage === 'function')
                    page.setLanguage(lang);
            }
        };
        const appearancePage = new AppearancePage(settings, client, applyLanguage);
        const agentPage = new AgentPage(client);
        const speechPage = new SpeechPage(client);
        const wakePage = new WakePage(client);
        const aboutPage = new AboutPage(client, initLang);
        pages = [appearancePage, agentPage, speechPage, wakePage, aboutPage];
        const toasts = [];
        const wakeToast = wakePage._toast.bind(wakePage);
        wakePage._toast = message => {
            toasts.push(message);
            wakeToast(message);
        };

        window = new Adw.PreferencesWindow();
        for (const page of pages)
            window.add(page);
        applyLanguage(initLang);
        wakePage.attachWindow(window);
        window.set_default_size(860, 740);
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

        count = readCalls().length;
        agentPage.yoloRow.set_active(true);
        await waitFor(() => callsSince(count, 'SetAgent').length > 0, 5000);
        call = callsSince(count, 'SetAgent')[0];
        check('bật YOLO gọi SetAgent({yolo: true})', call?.args?.[0]?.yolo === true, JSON.stringify(call));
        await waitFor(() => agentPage._agent?.yolo === true, 5000);
        count = readCalls().length;
        agentPage.yoloRow.set_active(false);
        await waitFor(() => callsSince(count, 'SetAgent').length > 0, 5000);
        call = callsSince(count, 'SetAgent')[0];
        check('tắt YOLO gọi SetAgent({yolo: false})', call?.args?.[0]?.yolo === false, JSON.stringify(call));
        await waitFor(() => agentPage._agent?.yolo === false, 5000);

        const agyIndex = agentPage._agents.findIndex(agent => agent.id === 'agy');
        count = readCalls().length;
        agentPage.agentRow.set_selected(agyIndex);
        await sleep(500);
        check('chọn agent không dùng được thì không gọi SetAgent',
            callsSince(count, 'SetAgent').length === 0, JSON.stringify(callsSince(count, 'SetAgent')));
        check('chọn agent không dùng được thì trả lựa chọn về agent cũ',
            agentPage.agentRow.get_selected() ===
                agentPage._agents.findIndex(agent => agent.id === agentPage._agent?.agent));

        // --- trang Giọng nói (ASR + TTS) ---
        await waitFor(() => !!speechPage._asr && !!speechPage._speech, 5000);
        check('mặc định nhận dạng là offline / groq / whisper-large-v3-turbo / vi',
            speechPage._asr.mode === 'offline' &&
            speechPage._asr.online_provider === 'groq' &&
            speechPage._asr.groq_model === 'whisper-large-v3-turbo' &&
            speechPage._asr.language === 'vi' &&
            !speechPage.asrOnlineGroup.sensitive,
            JSON.stringify(speechPage._asr));
        check('mặc định giọng đọc là auto / edge / Hoài My / vieneu / Trúc Ly',
            speechPage._speech.mode === 'auto' &&
            speechPage._speech.online_provider === 'edge' &&
            speechPage._speech.edge_voice === 'vi-VN-HoaiMyNeural' &&
            speechPage._speech.offline_provider === 'vieneu' &&
            speechPage._speech.vieneu_voice === 'Trúc Ly',
            JSON.stringify(speechPage._speech));
        await sleep(2200);  // chờ toast của bước chọn agent không dùng được tan
        await savePagePng(window, speechPage, 'prefs-speech');

        count = readCalls().length;
        speechPage.asrModeRow.set_selected(1);
        await waitFor(() => speechPage._asr?.mode === 'auto', 5000);
        check('bật ASR Online + Offline mở khoá nhóm Nhận dạng Online', speechPage.asrOnlineGroup.sensitive);

        count = readCalls().length;
        speechPage.groqKeyRow.set_text('gsk-test-key');
        speechPage.groqKeyRow.emit('apply');
        await waitFor(() => speechPage._asr?.groq_has_key === true && speechPage.groqKeyRow.get_text() === '', 5000);
        check('lưu API key Groq thành công',
            callsSince(count, 'SetAsr')[0]?.args?.[0]?.groq_api_key === 'gsk-test-key');

        count = readCalls().length;
        speechPage.asrOnlineProviderRow.set_selected(1);
        await waitFor(() => speechPage._asr?.online_provider === 'elevenlabs', 5000);
        check('chọn ElevenLabs Scribe hiện model STT', speechPage.elevenSttModelRow.visible);

        count = readCalls().length;
        speechPage.asrLangRow.set_selected(1);
        await waitFor(() => speechPage._asr?.language === '', 5000);
        check('chọn ngôn ngữ Tự động (mix Việt–Anh)', true);

        count = readCalls().length;
        speechPage.asrOfflineModelRow.set_selected(1);
        await waitFor(() => speechPage._asr?.offline_model === 'asr-whisper-base', 5000);
        check('đổi model offline sang asr-whisper-base', true);

        count = readCalls().length;
        speechPage.asrModeRow.set_selected(0);
        await waitFor(() => speechPage._asr?.mode === 'offline', 5000);
        check('chọn lại Chỉ Offline khoá nhóm Nhận dạng Online', !speechPage.asrOnlineGroup.sensitive);

        count = readCalls().length;
        speechPage.onlineProviderRow.set_selected(1);
        await waitFor(() => callsSince(count, 'SetSpeech').length > 0, 5000);
        await waitFor(() => speechPage.elevenKeyRow.visible && speechPage.elevenModelRow.visible, 5000);
        check('chọn ElevenLabs hiện ô API key, Model và Voice ID',
            speechPage.elevenKeyRow.visible && speechPage.elevenModelRow.visible && speechPage.elevenVoiceRow.visible);

        count = readCalls().length;
        speechPage.elevenKeyRow.set_text('test-el-key');
        speechPage.elevenKeyRow.emit('apply');
        await waitFor(() => speechPage._speech?.elevenlabs_has_key === true && speechPage.elevenKeyRow.get_text() === '', 5000);
        check('lưu API key ElevenLabs thành công',
            callsSince(count, 'SetSpeech')[0]?.args?.[0]?.elevenlabs_api_key === 'test-el-key' &&
            speechPage.elevenKeyRow.get_text() === '' &&
            speechPage.elevenKeyRow.get_show_apply_button() === true);

        count = readCalls().length;
        speechPage.elevenModelRow.set_text('eleven_multilingual_v2');
        speechPage.elevenModelRow.emit('apply');
        await waitFor(() => speechPage._speech?.elevenlabs_model === 'eleven_multilingual_v2', 5000);
        check('đổi model ElevenLabs gọi SetSpeech',
            speechPage.elevenModelRow.get_text() === 'eleven_multilingual_v2');

        count = readCalls().length;
        speechPage.vieneuVoiceRow.set_selected(1);
        await waitFor(() => speechPage._speech?.vieneu_voice === 'Ngọc Huyền', 5000);
        check('đổi giọng VieNeu sang Ngọc Huyền', true);

        count = readCalls().length;
        speechPage.offlineProviderRow.set_selected(1);
        await waitFor(() => speechPage.piperModelRow.visible, 5000);
        check('chọn Piper hiện danh sách model Piper', speechPage.piperModelRow.visible);

        count = readCalls().length;
        speechPage.modeRow.set_selected(1);
        await waitFor(() => speechPage._speech?.mode === 'offline', 5000);
        check('chọn Chỉ Offline khoá nhóm Online', !speechPage.onlineGroup.sensitive);

        count = readCalls().length;
        speechPage.ttsEnabledRow.set_active(false);
        await waitFor(() => callsSince(count, 'SetSpeech').length > 0, 5000);
        await waitFor(() => speechPage._speech?.enabled === false, 5000);
        check('tắt TTS gọi SetSpeech({enabled: false}) và khoá nhóm TTS nhưng giữ ASR mở',
            callsSince(count, 'SetSpeech')[0]?.args?.[0]?.enabled === false &&
            !speechPage.modeRow.sensitive &&
            !speechPage.onlineGroup.sensitive &&
            !speechPage.offlineGroup.sensitive &&
            speechPage.asrGroup.sensitive,
            JSON.stringify(speechPage._speech));
        count = readCalls().length;
        speechPage.ttsEnabledRow.set_active(true);
        await waitFor(() => speechPage._speech?.enabled === true, 5000);
        check('bật lại TTS mở lại nhóm TTS', speechPage.modeRow.sensitive && speechPage.offlineGroup.sensitive);

        count = readCalls().length;
        speechPage.testButton.emit('clicked');
        await waitFor(() => callsSince(count, 'TestSpeech').length > 0, 5000);
        check('bấm Nghe thử gọi TestSpeech', true);

        // --- trang Từ đánh thức ---
        await sleep(2800);  // chờ toast của bước lưu key tan trước khi chụp
        await savePagePng(window, wakePage, 'prefs-wake');

        count = readCalls().length;
        wakePage.wakeEnabledRow.set_active(false);
        await waitFor(() => callsSince(count, 'SetWake').length > 0, 5000);
        await waitFor(() => wakePage._enabled === false, 5000);
        check('tắt từ đánh thức gọi SetWake({enabled: false}) và khoá các nhóm bên dưới',
            callsSince(count, 'SetWake')[0]?.args?.[0]?.enabled === false &&
            !wakePage.voiceGroup.sensitive &&
            !wakePage.testGroup.sensitive &&
            !wakePage.keywordGroup.sensitive);
        count = readCalls().length;
        wakePage.wakeEnabledRow.set_active(true);
        await waitFor(() => callsSince(count, 'SetWake').length > 0, 5000);
        await waitFor(() => wakePage._enabled === true, 5000);
        await sleep(100);
        check('bật lại từ đánh thức mở khoá các nhóm',
            wakePage.voiceGroup.sensitive && wakePage.testGroup.sensitive && wakePage.keywordGroup.sensitive);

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
        await sleep(3200);  // chờ toast "Đã lưu" tan trước khi chụp
        await savePagePng(window, wakePage, 'prefs-wake-test', heard.row);

        count = readCalls().length;
        heard.addButton.emit('clicked');
        await waitFor(() => callsSince(count, 'CheckKeywords').length > 0, 5000);
        check('bấm Thêm thêm câu nghe được thành cách viết', wakePage._keywords.includes('HEY NECK O'));

        count = readCalls().length;
        wakePage.testToggle.emit('clicked');
        await waitFor(() => callsSince(count, 'StopWakeTest').length > 0, 5000);
        check('dừng nghe thử gọi StopWakeTest', callsSince(count, 'StopWakeTest').length > 0);

        // --- giọng của bạn ---
        check('chưa ghi mẫu giọng thì hiện trạng thái và nút Ghi mẫu giọng',
            wakePage.voiceStatusRow.title === 'Chưa ghi mẫu giọng: đang dò bằng cách viết' &&
                wakePage.enrollButton.label === 'Ghi mẫu giọng' && !wakePage.voiceSwitch.visible,
            `${wakePage.voiceStatusRow.title} / ${wakePage.enrollButton.label} / ${wakePage.voiceSwitch.visible}`);

        count = readCalls().length;
        wakePage.enrollButton.emit('clicked');
        await waitFor(() => wakePage.enrollBox.visible, 5000);
        check('bấm Ghi mẫu giọng mở khu vực ghi', wakePage.enrollBox.visible);
        wakePage.enrollCancel.emit('clicked');
        await waitFor(() => callsSince(count, 'StopVoiceEnroll').length > 0, 5000);
        check('huỷ giữa chừng gọi StopVoiceEnroll', callsSince(count, 'StopVoiceEnroll').length > 0);
        await waitFor(() => !wakePage._enrolling, 2000);
        check('huỷ xong đóng khu vực ghi', !wakePage.enrollBox.visible);

        count = readCalls().length;
        wakePage.enrollButton.emit('clicked');
        await waitFor(() => callsSince(count, 'StartVoiceEnroll').length > 0, 5000);
        check('bấm Ghi mẫu giọng gọi StartVoiceEnroll', callsSince(count, 'StartVoiceEnroll').length > 0);
        await waitFor(() => wakePage.enrollMessage.get_text().includes('Ngắn quá'), 5000);
        check('bước bị từ chối hiện lý do', wakePage.enrollMessage.get_text().includes('Ngắn quá'),
            wakePage.enrollMessage.get_text());
        await waitFor(() => wakePage.enrollProgress.get_text() === 'Đã nhận 4/4', 5000);
        check('nhận đủ bước thì tiến độ 4/4', wakePage.enrollProgress.get_text() === 'Đã nhận 4/4',
            wakePage.enrollProgress.get_text());
        await waitFor(() => !wakePage._enrolling, 8000);
        check('ghi xong có toast đã lưu', toasts.includes('Đã lưu 4 mẫu giọng'), JSON.stringify(toasts));
        await waitFor(() => wakePage.voiceStatusRow.title === 'Đang dùng 4 mẫu giọng', 5000);
        check('ghi xong trạng thái Đang dùng 4 mẫu giọng',
            wakePage.voiceStatusRow.title === 'Đang dùng 4 mẫu giọng', wakePage.voiceStatusRow.title);
        check('ghi xong nút thành Ghi lại', wakePage.enrollButton.label === 'Ghi lại', wakePage.enrollButton.label);
        check('ghi xong công tắc hiện và bật', wakePage.voiceSwitch.visible && wakePage.voiceSwitch.active,
            `${wakePage.voiceSwitch.visible}/${wakePage.voiceSwitch.active}`);

        count = readCalls().length;
        wakePage.voiceSwitch.active = false;
        await waitFor(() => callsSince(count, 'SetWake').length > 0, 5000);
        call = callsSince(count, 'SetWake')[0];
        check('tắt công tắc gọi SetWake({voice_enabled: false})',
            call?.args?.[0]?.voice_enabled === false, JSON.stringify(call));
        await waitFor(() => wakePage.voiceStatusRow.title === 'Có 4 mẫu giọng, đang tắt', 5000);
        check('tắt công tắc thì trạng thái đổi',
            wakePage.voiceStatusRow.title === 'Có 4 mẫu giọng, đang tắt', wakePage.voiceStatusRow.title);

        count = readCalls().length;
        wakePage.voiceSwitch.active = true;
        await waitFor(() => callsSince(count, 'SetWake').length > 0, 5000);
        call = callsSince(count, 'SetWake')[0];
        check('bật lại công tắc gọi SetWake({voice_enabled: true})',
            call?.args?.[0]?.voice_enabled === true, JSON.stringify(call));
        await waitFor(() => wakePage.voiceStatusRow.title === 'Đang dùng 4 mẫu giọng', 5000);

        count = readCalls().length;
        wakePage.testToggle.emit('clicked');
        await waitFor(() => callsSince(count, 'StartWakeTest').length > 0, 5000);
        await waitFor(() => wakePage._heardRows.some(entry => entry.row.get_title() === 'Điểm 0,88 (ngưỡng 0,80)'),
            5000);
        const scoreLow = wakePage._heardRows.find(entry => entry.row.get_title() === 'Điểm 0,62 (ngưỡng 0,80)');
        const scoreHigh = wakePage._heardRows.find(entry => entry.row.get_title() === 'Điểm 0,88 (ngưỡng 0,80)');
        check('nghe thử bằng mẫu giọng hiện dòng điểm thấp chưa đủ',
            scoreLow?.row.get_subtitle() === 'chưa đủ', scoreLow?.row.get_subtitle());
        check('nghe thử bằng mẫu giọng hiện dòng điểm cao bắt được',
            scoreHigh?.row.get_subtitle() === 'bắt được', scoreHigh?.row.get_subtitle());
        check('bắt được bằng mẫu giọng hiện nhãn riêng',
            scoreHigh?.hitLabels?.[0]?.get_text() === 'Bắt được (mẫu giọng)',
            scoreHigh?.hitLabels?.[0]?.get_text());
        count = readCalls().length;
        wakePage.testToggle.emit('clicked');
        await waitFor(() => callsSince(count, 'StopWakeTest').length > 0, 5000);

        count = readCalls().length;
        wakePage.voiceThresholdSpin.set_value(0.9);
        await waitFor(() => callsSince(count, 'SetWake').length > 0, 3000);
        call = callsSince(count, 'SetWake')[0];
        check('đổi ngưỡng mẫu giọng gọi SetWake({voice_threshold})',
            Math.abs(call?.args?.[0]?.voice_threshold - 0.9) < 1e-9, JSON.stringify(call));

        count = readCalls().length;
        wakePage.deleteButton.emit('clicked');
        await sleep(100);
        check('bấm Xoá mẫu giọng mở hộp hỏi lại', !!wakePage.deleteDialog);
        wakePage.deleteDialog.emit('response', 'ok');
        if (wakePage.deleteDialog.get_visible())
            wakePage.deleteDialog.close();
        await waitFor(() => callsSince(count, 'SetWake').length > 0, 5000);
        call = callsSince(count, 'SetWake')[0];
        check('xoá mẫu giọng gọi SetWake({voice_delete: true})',
            call?.args?.[0]?.voice_delete === true, JSON.stringify(call));
        await waitFor(() => wakePage.voiceStatusRow.title === 'Chưa ghi mẫu giọng: đang dò bằng cách viết', 5000);
        check('xoá xong về trạng thái chưa ghi',
            wakePage.voiceStatusRow.title === 'Chưa ghi mẫu giọng: đang dò bằng cách viết',
            wakePage.voiceStatusRow.title);
        check('xoá xong ẩn công tắc', !wakePage.voiceSwitch.visible);

        // --- daemon thoát rồi chạy lại ---
        daemon.force_exit();
        await waitFor(() => !nameHasOwner(DAEMON_NAME), 5000);
        await waitFor(() => agentPage.banner.revealed, 5000);
        check('daemon thoát thì banner hiện', agentPage.banner.revealed);
        check('daemon thoát thì các nhóm bị khoá', !agentPage.agentGroup.sensitive);

        daemon = spawnDaemon({FAKE_ENROLL_LOW: '1'});
        await waitFor(() => nameHasOwner(DAEMON_NAME), 10000);
        await waitFor(() => !agentPage.banner.revealed, 10000);
        check('daemon chạy lại thì banner ẩn', !agentPage.banner.revealed);

        // --- ghi mẫu giọng với độ đều thấp ---
        await waitFor(() => wakePage.voiceStatusRow.title === 'Chưa ghi mẫu giọng: đang dò bằng cách viết', 10000);
        count = readCalls().length;
        wakePage.enrollButton.emit('clicked');
        await waitFor(() => wakePage.enrollBox.visible, 5000);
        await waitFor(() => !wakePage._enrolling, 8000);
        await waitFor(() => wakePage.consistencyRow.visible, 5000);
        check('độ đều thấp thì hiện cảnh báo',
            wakePage.consistencyRow.visible && wakePage.consistencyRow.title.includes('0,70'),
            `${wakePage.consistencyRow.visible} / ${wakePage.consistencyRow.title}`);

        // --- trang Chung / Giao diện ---
        await sleep(3500);
        await savePagePng(window, appearancePage, 'prefs-general');
        count = readCalls().length;
        appearancePage.checkUpdatesRow.set_active(false);
        await waitFor(() => callsSince(count, 'SetGeneral').length > 0, 5000);
        check('tắt tự kiểm tra cập nhật gọi SetGeneral({check_updates: false})',
            callsSince(count, 'SetGeneral')[0]?.args?.[0]?.check_updates === false);
        count = readCalls().length;
        appearancePage.checkUpdatesRow.set_active(true);
        await waitFor(() => callsSince(count, 'SetGeneral').length > 0, 5000);

        appearancePage.languageRow.set_selected(1);
        await sleep(200);
        check('đổi ngôn ngữ sang English cập nhật tiêu đề cửa sổ và các trang ngay',
            settings.get_string('language') === 'en' &&
            window.get_title() === 'Islet Settings' &&
            appearancePage.get_title() === 'General' &&
            agentPage.get_title() === 'Assistant' &&
            speechPage.get_title() === 'Speech' &&
            wakePage.get_title() === 'Wake Word' &&
            aboutPage.get_title() === 'About',
            `${window.get_title()} / ${appearancePage.get_title()} / ${agentPage.get_title()} / ${speechPage.get_title()} / ${wakePage.get_title()} / ${aboutPage.get_title()}`);
        appearancePage.languageRow.set_selected(0);
        await sleep(200);
        check('đổi ngôn ngữ về Tiếng Việt cập nhật lại các trang',
            settings.get_string('language') === 'vi' &&
            window.get_title() === 'Cài đặt Islet' &&
            aboutPage.get_title() === 'Giới thiệu');

        // --- trang Giới thiệu ---
        count = readCalls().length;
        aboutPage.checkButton.emit('clicked');
        await waitFor(() => callsSince(count, 'CheckUpdate').length > 0, 5000);
        await waitFor(() => aboutPage.openReleaseButton.visible, 5000);
        check('kiểm tra cập nhật gọi CheckUpdate và hiện bản 0.2.0',
            aboutPage.statusRow.subtitle.includes('0.2.0') && aboutPage.openReleaseButton.visible,
            `${aboutPage.statusRow.subtitle} / ${aboutPage.openReleaseButton.visible}`);
        await sleep(1000);
        await savePagePng(window, aboutPage, 'prefs-about');

        window.set_visible_page(appearancePage);
        appearancePage.themeRow.set_selected(1);
        await sleep(200);
        check('trang giao diện ghi theme', settings.get_string('theme') === 'dark',
            settings.get_string('theme'));
        check('avatar mặc định là neko', settings.get_string('avatar') === 'neko',
            settings.get_string('avatar'));
        appearancePage.avatarRow.set_selected(1);
        await sleep(200);
        check('trang giao diện ghi avatar orb', settings.get_string('avatar') === 'orb',
            settings.get_string('avatar'));
        appearancePage.avatarRow.set_selected(0);
        await sleep(200);
        check('trang giao diện ghi avatar neko', settings.get_string('avatar') === 'neko',
            settings.get_string('avatar'));
        check('indicator mặc định bật', settings.get_boolean('show-indicator') === true);
        appearancePage.indicatorSwitch.set_active(false);
        await sleep(200);
        check('trang giao diện tắt indicator', settings.get_boolean('show-indicator') === false);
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
