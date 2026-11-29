// Cached Intl date formatters. Creating an Intl.DateTimeFormat costs far
// more than formatting with one; per-row formatting in long lists made it
// the top item of a scroll profile (T-1302).
const cache = new Map<string, Intl.DateTimeFormat>();

export function dateTimeFormat(
	locale: string,
	opts: Intl.DateTimeFormatOptions
): Intl.DateTimeFormat {
	const key = `${locale}|${JSON.stringify(opts)}`;
	let f = cache.get(key);
	if (!f) cache.set(key, (f = new Intl.DateTimeFormat(locale, opts)));
	return f;
}

/** Formats a unix timestamp in seconds. */
export function formatDate(ts: number, locale: string, opts: Intl.DateTimeFormatOptions): string {
	return dateTimeFormat(locale, opts).format(ts * 1000);
}
