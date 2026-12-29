/**
 * A program's title, or "" for the one a Windows console starts with: the
 * path of the program it runs (with "Administrator: " or the like before
 * it), which says nothing the folder's name would not say better.
 */
export function ownTitle(title: string): string {
  return /^([^\\:]*: )?([A-Za-z]:|\\\\[^\\]+)\\[^:]*\.(exe|com)$/i.test(title) ? "" : title;
}
