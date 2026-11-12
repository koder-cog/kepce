import { error } from '@sveltejs/kit';
import { htmlToMarkdown } from '$lib/domain/docs/htmlToMarkdown.js';

import genelBakisRaw from '../+page.svelte?raw';
import botPolitikasiRaw from '../bot-politikasi/+page.svelte?raw';
import menulerRaw from '../menuler/+page.svelte?raw';
import sehirlerRaw from '../sehirler/+page.svelte?raw';
import fiyatlandirmaRaw from '../fiyatlandirma/+page.svelte?raw';
import yorumlarRaw from '../yorumlar/+page.svelte?raw';
import kimlikDogrulamaRaw from '../kimlik-dogrulama/+page.svelte?raw';
import profillerVeIstatistiklerRaw from '../profiller-ve-istatistikler/+page.svelte?raw';
import veriGonderimiVeSistemRaw from '../veri-gonderimi-ve-sistem/+page.svelte?raw';

const DOCS_MAP = {
  'genel-bakis': htmlToMarkdown(genelBakisRaw),
  'bot-politikasi': htmlToMarkdown(botPolitikasiRaw),
  menuler: htmlToMarkdown(menulerRaw),
  sehirler: htmlToMarkdown(sehirlerRaw),
  fiyatlandirma: htmlToMarkdown(fiyatlandirmaRaw),
  yorumlar: htmlToMarkdown(yorumlarRaw),
  'kimlik-dogrulama': htmlToMarkdown(kimlikDogrulamaRaw),
  'profiller-ve-istatistikler': htmlToMarkdown(profillerVeIstatistiklerRaw),
  'veri-gonderimi-ve-sistem': htmlToMarkdown(veriGonderimiVeSistemRaw)
};

export function GET({ params }) {
  const markdown = DOCS_MAP[params.page];

  if (!markdown) {
    throw error(404, 'Belirtilen doküman bulunamadı.');
  }

  return new Response(markdown, {
    headers: {
      'Content-Type': 'text/plain; charset=utf-8',
      'Cache-Control': 'public, max-age=3600'
    }
  });
}
