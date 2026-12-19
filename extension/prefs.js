// Cửa sổ cài đặt của extension Islet. Chỉ là lớp mỏng: 5 trang nằm trong prefs/.
// Không import St, Clutter, Shell hay file trong lib/ (những thứ đó chỉ chạy trong shell).

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

import {resolveLang, tr} from './lib/i18n.js';
import {AboutPage} from './prefs/aboutPage.js';
import {AgentPage} from './prefs/agentPage.js';
import {AppearancePage} from './prefs/appearancePage.js';
import {SettingsClient} from './prefs/client.js';
import {SpeechPage} from './prefs/speechPage.js';
import {WakePage} from './prefs/wakePage.js';

export default class IsletPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        const client = new SettingsClient();
        const initLang = resolveLang(settings.get_string('language'));

        let pages = [];
        const applyLanguage = lang => {
            window.set_title(tr(lang, 'prefs_window_title'));
            for (const page of pages) {
                if (typeof page.setLanguage === 'function')
                    page.setLanguage(lang);
            }
        };

        const generalPage = new AppearancePage(settings, client, applyLanguage);
        const agentPage = new AgentPage(client);
        const speechPage = new SpeechPage(client);
        const wakePage = new WakePage(client);
        const aboutPage = new AboutPage(client, initLang);
        pages = [generalPage, agentPage, speechPage, wakePage, aboutPage];

        for (const page of pages)
            window.add(page);
        applyLanguage(initLang);
        wakePage.attachWindow(window);
        window.set_default_size(860, 740);

        window.connect('close-request', () => {
            wakePage.stopTest();
            client.destroy();
            return false;
        });
    }
}
