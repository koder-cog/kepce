/**
 * HTML ve Svelte içerik parçalarını standart ve temiz GitHub Flavored Markdown formatına dönüştürür.
 * Google Developer Documentation stili "Markdown olarak kopyala / görüntüle" işlevleri için kullanılır.
 * Svelte bileşenlerini doğrudan tek hakikat kaynağı (single source of truth) olarak okur.
 *
 * @param {HTMLElement|string} source
 * @param {string} [pageTitle]
 * @returns {string}
 */
export function htmlToMarkdown(source, pageTitle = '') {
  if (!source) return pageTitle ? `# ${pageTitle}\n\n` : '';

  let raw = typeof source === 'string' ? source : source.innerHTML || '';

  // Sayfa başlığını ContentPage title attribute'undan al (varsa)
  let title = pageTitle;
  if (!title) {
    const titleMatch = raw.match(/<ContentPage\s+title="([^"]+)"/);
    if (titleMatch) title = titleMatch[1];
  }

  // ContentPage etiketinin gövdesini ayıkla
  const bodyMatch = raw.match(/<ContentPage[^>]*>([\s\S]*?)<\/ContentPage\s*>/i);
  let html = bodyMatch ? bodyMatch[1] : raw;

  // Svelte şablon ve sayfa sarmalayıcılarını temizle
  html = html
    .replace(/<script\b[^<]*(?:(?!<\/script>)<[^<]*)*<\/script>/gis, '')
    .replace(/<style\b[^<]*(?:(?!<\/style>)<[^<]*)*<\/style>/gis, '')
    .replace(/<Seo\b[^>]*\/>/gis, '')
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<button\b[^<]*(?:(?!<\/button>)<[^<]*)*<\/button>/gis, '')
    .replace(/<nav\b[^<]*(?:(?!<\/nav>)<[^<]*)*<\/nav>/gis, '')
    .replace(/<div\b[^>]*class="[^"]*content-page__actions[^"]*"[^>]*>[\s\S]*?<\/div>/gis, '');

  // 1. Kod bloklarını koru ve yer tutucuya al
  const codeBlocks = [];
  html = html.replace(
    /<pre\b([^>]*)>\s*<code\b([^>]*)>([\s\S]*?)<\/code\s*>\s*<\/pre\s*>/gi,
    (match, preAttrs, codeAttrs, codeContent) => {
      const langMatch =
        preAttrs.match(/data-lang="([^"]+)"/i) ||
        codeAttrs.match(/class="[^"]*language-([a-zA-Z0-9_-]+)/i);
      const lang = langMatch ? langMatch[1].trim().toLowerCase() : '';
      const clean = decodeHtmlEntities(codeContent.trim());
      const placeholder = `\n\n%%%CODE_BLOCK_${codeBlocks.length}%%%\n\n`;
      codeBlocks.push(`\`\`\`${lang}\n${clean}\n\`\`\``);
      return placeholder;
    }
  );

  // 2. Tabloları GFM (GitHub Flavored Markdown) formatına çevir
  html = html.replace(
    /<div\b[^>]*class="[^"]*table-wrapper[^"]*"[^>]*>([\s\S]*?)<\/div\s*>/gi,
    '$1'
  );
  html = html.replace(/<table\b[^>]*>([\s\S]*?)<\/table\s*>/gi, (match, tableInner) => {
    const rows = [];
    for (const rowMatch of tableInner.matchAll(/<tr\b[^>]*>([\s\S]*?)<\/tr\s*>/gi)) {
      const cells = [];
      for (const cellMatch of rowMatch[1].matchAll(
        /<(?:th|td)\b[^>]*>([\s\S]*?)<\/(?:th|td)\s*>/gi
      )) {
        let cellText = cellMatch[1]
          .replace(
            /<code\b[^>]*>([\s\S]*?)<\/code\s*>/gi,
            (m, c) => '`' + decodeHtmlEntities(c).trim() + '`'
          )
          .replace(
            /<a\b[^>]*href="([^"]*)"[^>]*>([\s\S]*?)<\/a\s*>/gi,
            (m, h, l) => '[' + stripTags(l).trim() + '](' + h + ')'
          )
          .replace(/<(?:strong|b)\b[^>]*>([\s\S]*?)<\/(?:strong|b)\s*>/gi, '**$1**')
          .replace(/<(?:em|i)\b[^>]*>([\s\S]*?)<\/(?:em|i)\s*>/gi, '*$1*')
          .replace(/<br\b[^>]*\/?>/gi, ' ')
          .replace(/<[^>]+>/g, '')
          .replace(/\|/g, '\\|')
          .replace(/\s+/g, ' ')
          .trim();
        cells.push(decodeHtmlEntities(cellText));
      }
      if (cells.length > 0) rows.push(cells);
    }
    if (rows.length === 0) return '';
    const colCount = Math.max(...rows.map((r) => r.length));
    const header = rows[0];
    while (header.length < colCount) header.push('');
    const sep = Array(colCount).fill('---');
    let md = `\n\n| ${header.join(' | ')} |\n| ${sep.join(' | ')} |\n`;
    for (let i = 1; i < rows.length; i++) {
      const r = rows[i];
      while (r.length < colCount) r.push('');
      md += `| ${r.join(' | ')} |\n`;
    }
    return md + '\n';
  });

  // 3. Başlıklar
  html = html
    .replace(/<h1\b[^>]*>([\s\S]*?)<\/h1\s*>/gi, (m, c) => '\n\n# ' + cleanInline(c) + '\n\n')
    .replace(/<h2\b[^>]*>([\s\S]*?)<\/h2\s*>/gi, (m, c) => '\n\n## ' + cleanInline(c) + '\n\n')
    .replace(/<h3\b[^>]*>([\s\S]*?)<\/h3\s*>/gi, (m, c) => '\n\n### ' + cleanInline(c) + '\n\n')
    .replace(/<h4\b[^>]*>([\s\S]*?)<\/h4\s*>/gi, (m, c) => '\n\n#### ' + cleanInline(c) + '\n\n')
    .replace(/<blockquote\b[^>]*>([\s\S]*?)<\/blockquote\s*>/gi, (m, c) => {
      const lines = cleanInline(c)
        .split('\n')
        .map((l) => `> ${l}`)
        .join('\n');
      return `\n\n${lines}\n\n`;
    })
    .replace(/<hr\b[^>]*\/?>/gi, '\n\n---\n\n');

  // 4. Listeler
  html = html.replace(/<ul\b[^>]*>([\s\S]*?)<\/ul\s*>/gi, (m, inner) => {
    let listMd = '\n\n';
    for (const li of inner.matchAll(/<li\b[^>]*>([\s\S]*?)<\/li\s*>/gi)) {
      listMd += '- ' + cleanInline(li[1]) + '\n';
    }
    return listMd + '\n';
  });

  html = html.replace(/<ol\b[^>]*>([\s\S]*?)<\/ol\s*>/gi, (m, inner) => {
    let listMd = '\n\n';
    let idx = 1;
    for (const li of inner.matchAll(/<li\b[^>]*>([\s\S]*?)<\/li\s*>/gi)) {
      listMd += `${idx}. ` + cleanInline(li[1]) + '\n';
      idx++;
    }
    return listMd + '\n';
  });

  // 5. Paragraflar
  html = html.replace(/<p\b[^>]*>([\s\S]*?)<\/p\s*>/gi, (m, c) => '\n\n' + cleanInline(c) + '\n\n');

  // Kalan HTML etiketlerini temizle
  html = html.replace(/<[^>]+>/g, '');

  // 6. Kod bloklarını geri yerleştir
  for (let i = 0; i < codeBlocks.length; i++) {
    html = html.replace(`%%%CODE_BLOCK_${i}%%%`, codeBlocks[i]);
  }

  // Başlık ve gövdeyi birleştir, fazla boşlukları düzenle
  let result = title ? `# ${title.trim()}\n\n${html}` : html;
  result =
    result
      .replace(/[ \t]+$/gm, '')
      .replace(/\n{3,}/g, '\n\n')
      .trim() + '\n';

  return result;
}

function cleanInline(text) {
  if (!text) return '';
  return decodeHtmlEntities(
    text
      .replace(
        /<code\b[^>]*>([\s\S]*?)<\/code\s*>/gi,
        (m, c) => '`' + decodeHtmlEntities(c).trim() + '`'
      )
      .replace(
        /<a\b[^>]*href="([^"]*)"[^>]*>([\s\S]*?)<\/a\s*>/gi,
        (m, h, l) => '[' + stripTags(l).trim() + '](' + h + ')'
      )
      .replace(/<(?:strong|b)\b[^>]*>([\s\S]*?)<\/(?:strong|b)\s*>/gi, '**$1**')
      .replace(/<(?:em|i)\b[^>]*>([\s\S]*?)<\/(?:em|i)\s*>/gi, '*$1*')
      .replace(/<br\b[^>]*\/?>/gi, '\n')
      .replace(/<[^>]+>/g, '')
  )
    .replace(/\s+/g, ' ')
    .trim();
}

function stripTags(html) {
  return html.replace(/<[^>]+>/g, '');
}

function decodeHtmlEntities(str) {
  return str
    .replace(/&#123;/g, '{')
    .replace(/&#125;/g, '}')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&nbsp;/g, ' ');
}
