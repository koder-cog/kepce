import { render, screen } from '@testing-library/svelte';
import { describe, it, expect } from 'vitest';
import MenuCard from './MenuCard.svelte';

describe('MenuCard', () => {
  it('dolu menü verisiyle ikonları, yemekleri ve kaloriyi hatasız render eder', () => {
    const menu = {
      id: 1042,
      city_slug: 'istanbul',
      city_name: 'İstanbul',
      serve_date: '2026-12-23',
      meal_type: 'dinner',
      source_type: 'kepce-admin',
      verified: true,
      rating_sum: 4,
      vote_count: 6,
      comment_count: 2,
      calorie_range_min: 700,
      calorie_range_max: 900,
      items: [
        {
          order_index: 0,
          name: 'Mercimek Çorbası',
          is_alternative: false,
          amount: '200 ml',
          calories: 140,
          price: 30,
          master_data: {
            dish_id: 10,
            name: 'Mercimek Çorbası',
            is_celiac: false,
            is_vegan: true,
            is_vegetarian: true,
            total_votes: 10,
            like_ratio: 0.9,
            dislike_ratio: 0.1
          }
        }
      ],
      takeaways: [{ id: 1, name: 'Al Götür Menü 1', items: [] }]
    };

    const { container } = render(MenuCard, { props: { menu } });

    expect(screen.getByText('Akşam yemeği')).toBeTruthy();
    expect(screen.getByText('Mercimek Çorbası')).toBeTruthy();
    expect(screen.getByText('700 - 900 kcal')).toBeTruthy();
    expect(container.querySelectorAll('svg').length).toBeGreaterThan(0);
  });
});
