import { error } from '@sveltejs/kit';

// Component showcase for development only (T-705).
export function load() {
	if (!import.meta.env.DEV) error(404, 'Not found');
}
