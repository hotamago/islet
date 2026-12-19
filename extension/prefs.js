// Cửa sổ cài đặt của extension Islet. Chỉ là lớp mỏng: các trang nằm trong prefs/.
// Không import St, Clutter, Shell hay file trong lib/ (những thứ đó chỉ chạy trong shell).

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

import {SettingsClient} from './prefs/client.js';
import {AgentPage} from './prefs/agentPage.js';
import {SpeechPage} from './prefs/speechPage.js';
import {WakePage} from './prefs/wakePage.js';
import {AppearancePage} from './prefs/appearancePage.js';

export default class IsletPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        const client = new SettingsClient();
        const agentPage = new AgentPage(client);
        const speechPage = new SpeechPage(client);
        const wakePage = new WakePage(client);
        const appearancePage = new AppearancePage(settings);

        window.add(agentPage);
        window.add(speechPage);
        window.add(wakePage);
        window.add(appearancePage);
        wakePage.attachWindow(window);
        window.set_default_size(760, 680);
        window.set_title('Cài đặt Islet');

        window.connect('close-request', () => {
            wakePage.stopTest();
            client.destroy();
            return false;
        });
    }
}
