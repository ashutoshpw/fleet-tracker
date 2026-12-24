export const XML_HEADER = "<?xml version='1.0' encoding='UTF-8'?>";

/** Escapes text between tags. Characters that XML does not allow are dropped. */
export function escapeXml(text: string): string {
  return text
    .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll(']]>', ']]&gt;');
}

/** An element around XML text, in the short form when there is none. */
export const element = (name: string, content: string): string =>
  (content === '' ? `<${name}/>` : `<${name}>${content}</${name}>`);
