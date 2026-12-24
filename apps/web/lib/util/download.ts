/** Hands a file that was made in the browser to the user. */
export const saveFile = (blob: Blob, fileName: string): void => {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = fileName;
  link.click();
  // Some browsers start the download only after this call has returned.
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
};
