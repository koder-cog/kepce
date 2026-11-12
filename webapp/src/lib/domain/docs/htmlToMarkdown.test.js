import { describe, it, expect } from 'vitest';
import { htmlToMarkdown } from './htmlToMarkdown.js';

describe('htmlToMarkdown helper', () => {
  it('başlık, paragraf ve kod bloklarını standart Markdown formatına çevirir', () => {
    const html = `
      <h2>Kök Adres</h2>
      <p>Servisin temel adresi şöyledir:</p>
      <pre><code>https://kepce.org/api/v1</code></pre>
    `;
    const md = htmlToMarkdown(html, 'Açık API');
    expect(md).toContain('# Açık API');
    expect(md).toContain('## Kök Adres');
    expect(md).toContain('Servisin temel adresi şöyledir:');
    expect(md).toContain('```\nhttps://kepce.org/api/v1\n```');
  });

  it('bağlantı ve satır içi kodları doğru dönüştürür', () => {
    const html =
      '<p>Daha fazla bilgi için <a href="/kullanim-kosullari">Kullanım Koşulları</a> ve <code>today</code> parametresi geçerlidir.</p>';
    const md = htmlToMarkdown(html);
    expect(md).toContain('[Kullanım Koşulları](/kullanim-kosullari)');
    expect(md).toContain('`today`');
  });

  it('listeleri madde işaretli olarak dönüştürür', () => {
    const html = `
      <ul>
        <li>Birinci madde</li>
        <li>İkinci madde</li>
      </ul>
    `;
    const md = htmlToMarkdown(html);
    expect(md).toContain('- Birinci madde');
    expect(md).toContain('- İkinci madde');
  });

  it('tabloları standart Markdown tablo sözdizimine dönüştürür', () => {
    const html = `
      <table>
        <thead>
          <tr><th>Parametre</th><th>Tür</th></tr>
        </thead>
        <tbody>
          <tr><td>city</td><td>string</td></tr>
        </tbody>
      </table>
    `;
    const md = htmlToMarkdown(html);
    expect(md).toContain('| Parametre | Tür |');
    expect(md).toContain('| --- | --- |');
    expect(md).toContain('| city | string |');
  });
});
