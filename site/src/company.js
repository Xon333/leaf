export const COMPANY_CENTS = 2900;

const DOMAIN = /^(?=.{1,253}$)(?:[a-z\d](?:[a-z\d-]{0,61}[a-z\d])?\.)+[a-z]{2,63}$/;

export const isDomain = (s) => typeof s === "string" && DOMAIN.test(s);

export const domainOf = (website) => {
  if (typeof website !== "string") return null;
  const raw = website.trim();
  let url;
  try {
    url = new URL(/^[a-z][a-z\d+.-]*:\/\//i.test(raw) ? raw : `https://${raw}`);
  } catch {
    return null;
  }
  if (url.protocol !== "https:" && url.protocol !== "http:") return null;
  const host = url.hostname.toLowerCase().replace(/^www\./, "");
  return isDomain(host) ? host : null;
};
