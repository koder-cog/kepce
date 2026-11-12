import { describe, it, expect } from 'vitest';
import { GET as getApiRoot } from '../../../routes/(public)/api.md.txt/+server.js';
import { GET as getApiPage } from '../../../routes/(public)/api/[page].md.txt/+server.js';

describe('Markdown doküman uç noktaları', () => {
  it('/api.md.txt kök dokümanını Markdown metin olarak döner', async () => {
    const res = getApiRoot();
    expect(res.status).toBe(200);
    expect(res.headers.get('Content-Type')).toContain('text/plain');
    const text = await res.text();
    expect(text).toContain('# Genel Bakış');
    expect(text).toContain('https://kepce.org/api/v1');
  });

  const pages = [
    'genel-bakis',
    'bot-politikasi',
    'menuler',
    'sehirler',
    'fiyatlandirma',
    'yorumlar',
    'kimlik-dogrulama',
    'profiller-ve-istatistikler',
    'veri-gonderimi-ve-sistem'
  ];

  for (const page of pages) {
    it(`/api/${page}.md.txt sayfasını başarıyla Markdown olarak döner`, async () => {
      const res = getApiPage({ params: { page } });
      expect(res.status).toBe(200);
      expect(res.headers.get('Content-Type')).toContain('text/plain');
      const text = await res.text();
      expect(text.length).toBeGreaterThan(50);
      expect(text.startsWith('# ')).toBe(true);

      // Tablo içeren sayfalarda GFM tablo sözdizimini (pipe ve ayırıcı) denetle
      if (['bot-politikasi', 'menuler', 'fiyatlandirma'].includes(page)) {
        expect(text).toContain('| --- |');
      }
    });
  }

  it('geçersiz sayfa istendiğinde 404 fırlatır', () => {
    expect(() => getApiPage({ params: { page: 'bilinmeyen-sayfa' } })).toThrow();
  });
});
