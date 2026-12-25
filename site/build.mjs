// Baut die Seite nach dist/. Nur die hier genannten Dateien werden veröffentlicht.
import { cpSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

process.chdir(path.dirname(fileURLToPath(import.meta.url)));
await import('./scripts/build-shell.mjs');
mkdirSync('dist/assets', { recursive: true });
for (const f of ['index.html', '404.html', 'mitmachen.html', 'faq.html', 'styles.css', 'app.js', '_headers', '_redirects', 'robots.txt', 'sitemap.xml', 'favicon.ico', 'favicon.png', 'apple-touch-icon.png', 'assets/icon-192.png', 'assets/nauti-logo.png', 'assets/bilder', 'assets/fonts', 'assets/shell']) cpSync(f, `dist/${f}`, { recursive: true });
