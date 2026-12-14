// Plugin SWEX : envoie chaque échange avec le serveur du jeu à `swrayon live`, et en garde un
// journal local. Lecture seule : il ne modifie ni n'envoie rien au jeu.
// À copier dans le dossier `plugins` de SWEX (Settings → Files path), puis redémarrer SWEX.
const fs = require('fs');
const path = require('path');

// Retire le jeton de session à toutes les profondeurs : il ne quitte jamais SWEX.
function strip(value) {
  if (Array.isArray(value)) return value.map(strip);
  if (value && typeof value === 'object') {
    const out = {};
    for (const [key, inner] of Object.entries(value)) {
      if (key !== 'session_key') out[key] = strip(inner);
    }
    return out;
  }
  return value;
}

module.exports = {
  defaultConfig: {
    enabled: true,
    url: 'http://127.0.0.1:7777/event',
    keepJournal: true,
  },
  defaultConfigDetails: {
    url: { label: 'swrayon live URL (POST)', type: 'input' },
    keepJournal: { label: 'Also append every event to swrayon-live.jsonl in the files folder' },
  },
  pluginName: 'SwrayonLive',
  pluginDescription: 'Streams every game event to swrayon (read-only).',
  failing: false,
  init(proxy, config) {
    // ponytail: toutes les commandes partent, sans filtre, pour relever de vrais exemples ; à
    // restreindre aux commandes utiles une fois le parseur écrit.
    proxy.on('apiCommand', (req, resp) => {
      const settings = config.Config.Plugins[this.pluginName];
      if (!settings.enabled) return;
      const line = JSON.stringify({ ts: Date.now(), command: req.command, req: strip(req), resp: strip(resp) });
      if (settings.keepJournal) this.journal(proxy, config, line);
      this.send(proxy, settings.url, line);
    });
  },
  journal(proxy, config, line) {
    // ponytail: un seul fichier qui grossit sans rotation (un login pèse plusieurs Mo).
    fs.appendFile(path.join(config.Config.App.filesPath, 'swrayon-live.jsonl'), line + '\n', (error) => {
      if (error) proxy.log({ type: 'error', source: 'plugin', name: this.pluginName, message: `Journal: ${error.message}` });
    });
  },
  async send(proxy, url, line) {
    try {
      const resp = await fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: line,
        signal: AbortSignal.timeout(5000),
      });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      if (this.failing) {
        this.failing = false;
        proxy.log({ type: 'success', source: 'plugin', name: this.pluginName, message: `swrayon reachable again at ${url}` });
      }
    } catch (error) {
      // ponytail: un évènement perdu n'est pas renvoyé ; le journal local et le prochain login le rattrapent.
      if (!this.failing) {
        this.failing = true;
        proxy.log({ type: 'warning', source: 'plugin', name: this.pluginName, message: `Cannot reach swrayon at ${url}: ${error.message}` });
      }
    }
  },
};
