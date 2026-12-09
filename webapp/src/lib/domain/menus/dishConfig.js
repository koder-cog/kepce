/**
 * Dish category and constraint style helpers for moderation tables and modals.
 */

export const DISH_CATEGORY_CONFIG = {
  soup: { label: 'Çorba', color: 'var(--color-accent-tertiary)' },
  main: { label: 'Ana Yemek', color: 'var(--color-accent-primary)' },
  side: { label: 'Ara Sıcak / Garnitür', color: 'var(--color-accent-secondary)' },
  dessert: { label: 'Tatlı / Meyve', color: 'var(--color-warning)' },
  drink: { label: 'İçecek', color: 'var(--color-accent-positive)' },
  bread: { label: 'Unlu Mamül', color: 'var(--color-text-secondary)' },
  extra: { label: 'Ekstra', color: 'var(--color-text-muted)' }
};

export function getDishCategoryLabel(cat) {
  return DISH_CATEGORY_CONFIG[cat]?.label || 'Belirtilmemiş';
}

export function getDishConstraintStyle(constraint) {
  switch (constraint) {
    case 'Vegan':
      return '--pill-bg: rgba(var(--color-accent-positive-rgb), 0.1); --pill-color: var(--color-accent-positive); --pill-border: rgba(var(--color-accent-positive-rgb), 0.2);';
    case 'Vejetaryen':
      return '--pill-bg: rgba(var(--color-accent-primary-rgb), 0.1); --pill-color: var(--color-accent-primary); --pill-border: rgba(var(--color-accent-primary-rgb), 0.2);';
    case 'Glutensiz':
      return '--pill-bg: rgba(var(--color-warning-rgb), 0.1); --pill-color: var(--color-warning); --pill-border: rgba(var(--color-warning-rgb), 0.2);';
    case 'Yüksek Protein':
      return '--pill-bg: rgba(var(--color-accent-secondary-rgb), 0.1); --pill-color: var(--color-accent-secondary); --pill-border: rgba(var(--color-accent-secondary-rgb), 0.2);';
    case 'Çiğ':
      return '--pill-bg: rgba(var(--color-accent-tertiary-rgb), 0.1); --pill-color: var(--color-accent-tertiary); --pill-border: rgba(var(--color-accent-tertiary-rgb), 0.2);';
    default:
      return '';
  }
}
