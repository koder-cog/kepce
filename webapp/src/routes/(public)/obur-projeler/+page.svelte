<script>
  import { icon } from '$lib/components/ui/icons.js';
  import ContentPage from '$lib/components/layout/ContentPage.svelte';
  import Seo from '$lib/components/ui/Seo.svelte';
  import { PROJECT_GROUPS } from '$lib/data/projects.js';

  // Tüm projeleri düzleştirip ItemList şeması oluşturalım
  const allProjects = PROJECT_GROUPS.flatMap((g) => g.projects);

  function getAuthorHref(url) {
    if (!url) return '';
    if (url.includes('@') && !url.startsWith('mailto:')) {
      return `mailto:${url}`;
    }
    return url;
  }

  const oburProjelerSchema = {
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'BreadcrumbList',
        itemListElement: [
          {
            '@type': 'ListItem',
            position: 1,
            name: 'Ana Sayfa',
            item: 'https://kepce.org/'
          },
          {
            '@type': 'ListItem',
            position: 2,
            name: 'Öbür Projeler',
            item: 'https://kepce.org/obur-projeler'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/obur-projeler#webpage',
        url: 'https://kepce.org/obur-projeler',
        name: 'Öbür Projeler | Kepçe',
        description: 'Kepçe ekibinin ve diğer geliştiricilerin yürüttüğü bağımsız projeler.',
        inLanguage: 'tr-TR'
      },
      {
        '@type': 'ItemList',
        name: 'Kepçe Ekosistemi ve Diğer Projeler',
        itemListElement: allProjects.map((p, idx) => ({
          '@type': 'ListItem',
          position: idx + 1,
          name: p.title,
          description: p.desc,
          url: p.link.isExternal ? p.link.url : `https://kepce.org${p.link.url}`
        }))
      },
      {
        '@type': 'Organization',
        '@id': 'https://kepce.org/#organization',
        name: 'Kepçe',
        url: 'https://kepce.org/',
        logo: 'https://kepce.org/icon-512.png'
      }
    ]
  };
</script>

<Seo
  title="Öbür Projeler | Kepçe"
  description="Kepçe ekibinin ve diğer geliştiricilerin yürüttüğü bağımsız projeler."
  image="https://kepce.org/api/v1/public/og/page/obur-projeler"
  schema={oburProjelerSchema}
/>

<ContentPage title="Öbür Projeler">
  {#snippet meta()}
    <span class="content-page__date">
      "Ya geçen gün şöyle bi uygulama yaptım, bu da burada dursun" dediğin bir projen varsa
      <a href="/iletisim" class="text-link" data-link>bana söyle</a> de listeye ekleyeyim. Özgür yazılımlar
      başımızın tacıdır.
    </span>
  {/snippet}

  <p>
    Bunlar Kepçe ekibinin veya diğer geliştiricilerin internetin başka köşelerinde yürüttüğü
    işlerdir. Kepçe'nin tabldot menüsüyle doğrudan bir bağı bulunmaz. Bu yüzden bu uygulamaların yol
    açacağı sorun, dert, tasa ve sıkıntılarla ilgili kendi geliştiricisine başvurunuz.
  </p>

  {#each PROJECT_GROUPS as group}
    <section class="project-group">
      <h2>{group.title}</h2>
      <p>{group.desc}</p>

      <div class="project-cards">
        {#each group.projects as project}
          <article class="project-card">
            <div class="project-card__header">
              <h3 class="project-card__title">{project.title}</h3>
            </div>

            <p class="project-card__desc">{project.desc}</p>

            <div class="project-card__meta">
              <span class="project-card__author">
                <a
                  href={getAuthorHref(project.author.url)}
                  target={project.author.url.startsWith('http') ? '_blank' : undefined}
                  rel={project.author.url.startsWith('http') ? 'noopener' : undefined}
                  class="site-footer__link"
                >
                  {project.author.name}
                </a>
              </span>
            </div>

            <div class="project-card__footer">
              <a
                href={project.link.url}
                target={project.link.isExternal ? '_blank' : undefined}
                rel={project.link.isExternal ? 'noopener' : undefined}
                class="btn btn--secondary btn--squish"
                data-link={!project.link.isExternal}
              >
                <span>{project.link.label}</span>
                {#if project.link.isExternal}
                  {@html icon('externalLink', 14)}
                {/if}
              </a>
            </div>
          </article>
        {/each}
      </div>
    </section>
  {/each}
</ContentPage>
