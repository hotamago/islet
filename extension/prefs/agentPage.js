// Trang "Trợ lý" của cửa sổ cài đặt: chọn agent lớp 2, model, effort và phiên.
// Nhận SettingsClient qua tham số để test dựng được trang mà không cần lớp ExtensionPreferences.

import Adw from 'gi://Adw';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {tr} from '../lib/i18n.js';
import {setEntryText} from './client.js';

const SESSION_PAGE_SIZE = 15;
const SESSION_MAX = 50;

function removeChild(group, widget) {
    if (widget.get_parent())
        group.remove(widget);
}

function relativeTime(iso, lang = 'vi') {
    if (!iso)
        return '';
    const then = GLib.DateTime.new_from_iso8601(iso, null);
    if (!then)
        return '';
    const seconds = Math.round(GLib.DateTime.new_now_utc().difference(then) / 1e6);
    if (seconds < 60)
        return tr(lang, 'ag_time_now');
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60)
        return tr(lang, 'ag_time_min', {n: minutes});
    const hours = Math.floor(minutes / 60);
    if (hours < 24)
        return tr(lang, 'ag_time_hour', {n: hours});
    const days = Math.floor(hours / 24);
    if (days < 30)
        return tr(lang, 'ag_time_day', {n: days});
    const months = Math.floor(days / 30);
    if (months < 12)
        return tr(lang, 'ag_time_month', {n: months});
    return tr(lang, 'ag_time_year', {n: Math.floor(months / 12)});
}

export const AgentPage = GObject.registerClass(
class AgentPage extends Adw.PreferencesPage {
    _init(client) {
        super._init({
            title: tr('vi', 'tab_agent'),
            icon_name: 'system-users-symbolic',
        });

        this._client = client;
        this._lang = 'vi';
        this._agents = [];
        this._agent = null;
        this._options = null;
        this._models = [];
        this._efforts = [];
        this._sessions = [];
        this._sessionRows = [];
        this._sessionLimit = SESSION_PAGE_SIZE;
        this._moreInGroup = false;
        this._guard = false;
        this._loading = false;

        this.banner = new Adw.Banner({title: 'Daemon Islet không chạy', revealed: false});
        this.banner.connect('button-clicked', () => this._reload());

        this.agentGroup = new Adw.PreferencesGroup({title: 'Agent'});
        this.add(this.agentGroup);

        this.agentRow = new Adw.ComboRow({title: 'Agent'});
        this.agentRow.connect('notify::selected', () => this._onAgentSelected());
        this.agentGroup.add(this.agentRow);

        this.statusRow = new Adw.ActionRow({title: 'Trạng thái', subtitle: 'Sẵn sàng'});
        this.agentGroup.add(this.statusRow);

        this.yoloRow = new Adw.SwitchRow({
            title: 'Chế độ YOLO',
            subtitle: 'Tự động cho phép agent chạy công cụ mà không hỏi xác nhận',
        });
        this.yoloRow.connect('notify::active', () => this._onYoloToggled());
        this.agentGroup.add(this.yoloRow);

        this.modelGroup = new Adw.PreferencesGroup({title: 'Model'});
        this.add(this.modelGroup);

        this.modelRow = new Adw.ComboRow({title: 'Model'});
        this.modelRow.connect('notify::selected', () => this._onModelSelected());
        this.modelGroup.add(this.modelRow);

        this.customModelRow = new Adw.EntryRow({title: 'Tên model khác'});
        this.customModelRow.set_show_apply_button(true);
        this.customModelRow.connect('apply', () => this._onCustomModel());
        this.customModelRow.visible = false;
        this.modelGroup.add(this.customModelRow);

        this.effortRow = new Adw.ComboRow({title: 'Effort'});
        this.effortRow.connect('notify::selected', () => this._onEffortSelected());
        this.modelGroup.add(this.effortRow);

        this.sessionGroup = new Adw.PreferencesGroup({title: 'Phiên'});
        this.add(this.sessionGroup);

        this.reloadButton = new Gtk.Button({
            icon_name: 'view-refresh-symbolic',
            valign: Gtk.Align.CENTER,
            tooltip_text: 'Tải lại danh sách phiên',
        });
        this.reloadButton.add_css_class('flat');
        this.reloadButton.connect('clicked', () => this._loadSessions().catch(e => this._toast(e.message)));
        this.sessionGroup.set_header_suffix(this.reloadButton);

        this.newSessionRow = new Adw.ActionRow({title: 'Phiên mới', activatable: true});
        this.newSessionRow.add_suffix(new Gtk.Image({icon_name: 'list-add-symbolic', valign: Gtk.Align.CENTER}));
        this.newSessionRow.connect('activated', () => this._setSession('new'));
        this.sessionGroup.add(this.newSessionRow);

        this.moreRow = new Adw.ActionRow({title: 'Xem thêm', activatable: true});
        this.moreRow.connect('activated', () => {
            this._sessionLimit = SESSION_MAX;
            this._renderSessions();
        });
        this.moreRow.visible = false;
        this.sessionGroup.add(this.moreRow);
        this._moreInGroup = true;

        this._client.connect('daemon-changed', (_client, running) => this._onDaemonChanged(running));
        this._client.connect('agent-changed', (_client, agent) => this._onAgentChanged(agent));
        this._reload();
    }

    setLanguage(lang) {
        this._lang = lang === 'en' ? 'en' : 'vi';
        this.title = tr(this._lang, 'tab_agent');
        this.banner.title = tr(this._lang, 'daemon_offline_banner');
        this.agentGroup.title = tr(this._lang, 'grp_agent');
        this.agentRow.title = tr(this._lang, 'ag_agent_title');
        this.statusRow.title = tr(this._lang, 'ag_status_title');
        this.statusRow.subtitle = this._agent?.error || tr(this._lang, 'ag_status_ready');
        this.yoloRow.title = tr(this._lang, 'ag_yolo_title');
        this.yoloRow.subtitle = tr(this._lang, 'ag_yolo_sub');
        this.modelGroup.title = tr(this._lang, 'grp_model');
        this.modelRow.title = tr(this._lang, 'ag_model_title');
        this.customModelRow.title = tr(this._lang, 'ag_custom_model_title');
        this.effortRow.title = tr(this._lang, 'ag_effort_title');
        this.sessionGroup.title = tr(this._lang, 'grp_session');
        this.reloadButton.tooltip_text = tr(this._lang, 'ag_reload_tip');
        this.newSessionRow.title = tr(this._lang, 'ag_new_session');
        this.moreRow.title = tr(this._lang, 'ag_more');
        if (this._agents.length)
            this._renderAgents();
        if (this._options)
            this._renderOptions();
        if (this._sessions.length)
            this._renderSessions();
    }

    _toast(message) {
        const root = this.get_root();
        if (root && typeof root.add_toast === 'function')
            root.add_toast(new Adw.Toast({title: message, timeout: 2}));
        else
            console.warn(`Islet prefs: ${message}`);
    }

    _updateDaemonUi(running) {
        this.banner.revealed = !running;
        for (const group of [this.agentGroup, this.modelGroup, this.sessionGroup])
            group.sensitive = running;
    }

    _onDaemonChanged(running) {
        this._updateDaemonUi(running);
        if (running)
            this._reload();
    }

    async _reload() {
        if (this._loading)
            return;
        this._loading = true;
        try {
            await this._client.ready();
            this._updateDaemonUi(this._client.running);
            if (!this._client.running)
                return;
            const [agents] = await this._client.listAgents();
            this._agents = agents.map(([id, name, usable, detail]) => ({id, name, usable, detail}));
            this._renderAgents();
            const [agent] = await this._client.getAgent();
            this._applyAgent(agent);
            await this._loadOptions();
            await this._loadSessions();
        } catch (e) {
            this._toast(e.message);
        } finally {
            this._loading = false;
        }
    }

    _renderAgents() {
        const unavail = tr(this._lang, 'ag_unavailable_suffix');
        const labels = this._agents.map(a => a.usable ? a.name : `${a.name} ${unavail}`);
        this._guard = true;
        this.agentRow.set_model(Gtk.StringList.new(labels));
        const index = this._agents.findIndex(a => a.id === this._agent?.agent);
        this.agentRow.set_selected(index >= 0 ? index : 0);
        this._guard = false;
    }

    _selectAgent(id) {
        const index = this._agents.findIndex(a => a.id === id);
        if (index < 0)
            return;
        this._guard = true;
        this.agentRow.set_selected(index);
        this._guard = false;
    }

    _applyAgent(agent) {
        this._agent = agent;
        this.statusRow.subtitle = agent.error || tr(this._lang, 'ag_status_ready');
        this._guard = true;
        this.yoloRow.set_active(!!agent.yolo);
        this._guard = false;
        this._selectAgent(agent.agent);
        this._renderSessions();
    }

    _onAgentChanged(agent) {
        if (!agent)
            return;
        const changed = agent.agent !== this._agent?.agent;
        this._applyAgent(agent);
        if (changed) {
            this._loadOptions().catch(e => this._toast(e.message));
            this._loadSessions().catch(e => this._toast(e.message));
        }
    }

    async _onAgentSelected() {
        if (this._guard)
            return;
        const agent = this._agents[this.agentRow.get_selected()];
        if (!agent)
            return;
        if (!agent.usable) {
            this._toast(agent.detail || tr(this._lang, 'ag_unusable'));
            this._selectAgent(this._agent?.agent);
            return;
        }
        if (agent.id === this._agent?.agent)
            return;
        await this._setAgent({agent: agent.id}, this.agentRow);
    }

    _busyStart(row) {
        const spinner = new Gtk.Spinner({valign: Gtk.Align.CENTER});
        spinner.start();
        row.add_suffix(spinner);
        return spinner;
    }

    _busyStop(row, spinner) {
        spinner.stop();
        row.remove(spinner);
    }

    async _onYoloToggled() {
        if (this._guard)
            return;
        const active = this.yoloRow.get_active();
        if (active === !!this._agent?.yolo)
            return;
        const spinner = this._busyStart(this.yoloRow);
        try {
            const [agent] = await this._client.setAgent({yolo: active});
            this._applyAgent(agent);
        } catch (e) {
            this._toast(e.message);
            this._guard = true;
            this.yoloRow.set_active(!!this._agent?.yolo);
            this._guard = false;
        } finally {
            this._busyStop(this.yoloRow, spinner);
        }
    }

    async _setAgent(changes, row) {
        const spinner = row ? this._busyStart(row) : null;
        try {
            const [agent] = await this._client.setAgent(changes);
            this._applyAgent(agent);
            await this._loadOptions();
            await this._loadSessions();
        } catch (e) {
            this._toast(e.message);
            this._selectAgent(this._agent?.agent);
            this._renderOptions();
        } finally {
            if (spinner)
                this._busyStop(row, spinner);
        }
    }

    async _loadOptions() {
        const [options] = await this._client.agentOptions();
        this._options = options;
        this._renderOptions();
    }

    _renderOptions() {
        const options = this._options;
        if (!options)
            return;

        this._models = [['', tr(this._lang, 'ag_model_default')], ...(options.models ?? [])];
        this._guard = true;
        this.modelRow.set_model(Gtk.StringList.new(this._models.map(([, label]) => label)));
        let index = this._models.findIndex(([value]) => value === (options.model ?? ''));
        if (index < 0)
            index = 0;
        this.modelRow.set_selected(index);
        this._guard = false;

        this.customModelRow.visible = !!options.custom_model;
        if (options.custom_model)
            setEntryText(this.customModelRow, options.model ?? '');

        this._efforts = [['', tr(this._lang, 'ag_effort_default')], ...(options.efforts ?? [])];
        this._guard = true;
        this.effortRow.set_model(Gtk.StringList.new(this._efforts.map(([, label]) => label)));
        let effortIndex = this._efforts.findIndex(([value]) => value === (options.effort ?? ''));
        if (effortIndex < 0)
            effortIndex = 0;
        this.effortRow.set_selected(effortIndex);
        this._guard = false;
    }

    async _onModelSelected() {
        if (this._guard)
            return;
        const entry = this._models[this.modelRow.get_selected()];
        if (!entry)
            return;
        const [value] = entry;
        if (value === (this._options?.model ?? ''))
            return;
        await this._setAgent({model: value}, this.modelRow);
    }

    async _onCustomModel() {
        const text = this.customModelRow.get_text().trim();
        if (text === (this._options?.model ?? ''))
            return;
        await this._setAgent({model: text}, this.customModelRow);
    }

    async _onEffortSelected() {
        if (this._guard)
            return;
        const entry = this._efforts[this.effortRow.get_selected()];
        if (!entry)
            return;
        const [value] = entry;
        if (value === (this._options?.effort ?? ''))
            return;
        await this._setAgent({effort: value}, this.effortRow);
    }

    async _loadSessions() {
        const [sessions] = await this._client.listSessions();
        this._sessions = sessions.map(([id, title, cwd, updated]) => ({id, title, cwd, updated}));
        this._renderSessions();
    }

    _renderSessions() {
        for (const {row} of this._sessionRows)
            removeChild(this.sessionGroup, row);
        this._sessionRows = [];
        if (this._moreInGroup) {
            removeChild(this.sessionGroup, this.moreRow);
            this._moreInGroup = false;
        }

        const pinned = this._agent?.session ?? '';
        for (const session of this._sessions.slice(0, this._sessionLimit)) {
            const title = session.title || session.id.slice(0, 8);
            const subtitle = [session.cwd, relativeTime(session.updated, this._lang)].filter(Boolean).join(' · ');
            const row = new Adw.ActionRow({title, subtitle, activatable: true});
            if (session.id === pinned)
                row.add_suffix(new Gtk.Image({icon_name: 'object-select-symbolic', valign: Gtk.Align.CENTER}));
            row.connect('activated', () => this._setSession(session.id));
            this.sessionGroup.add(row);
            this._sessionRows.push({id: session.id, row});
        }

        this.sessionGroup.add(this.moreRow);
        this._moreInGroup = true;
        this.moreRow.visible = this._sessions.length > this._sessionLimit;
    }

    async _setSession(id) {
        const row = id === 'new'
            ? this.newSessionRow
            : this._sessionRows.find(session => session.id === id)?.row ?? this.newSessionRow;
        await this._setAgent({session: id}, row);
    }
});
