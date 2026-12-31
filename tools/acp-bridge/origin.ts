export const PUBLIC_ORIGIN = 'https://kanithanj-ai.vercel.app';

const DEV_ORIGIN = /^http:\/\/(localhost|127\.0\.0\.1):([1-9][0-9]{0,4})$/;

export const originAllowed = (origin: string | undefined): boolean => {
  if (!origin) return false;
  if (origin === PUBLIC_ORIGIN) return true;
  const match = DEV_ORIGIN.exec(origin);
  if (!match) return false;
  const port = Number(match[2]);
  return port >= 1 && port <= 65535;
};
