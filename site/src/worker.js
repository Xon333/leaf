import { favicon } from "./favicon.js";
import { sponsor } from "./sponsor.js";
import { list, webhook } from "./sponsors.js";

const SHELL_CLIENT = /^(curl|wget|fetch|httpie|xh|powershell)\b/i;

const UNFURL =
  /discordbot|twitterbot|facebookexternalhit|facebot|slackbot|linkedinbot|telegrambot|whatsapp|embedly|pinterest|redditbot|applebot|bingpreview|skypeuripreview|quora link preview|vkshare|imessagebot/i;

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    if (url.pathname === "/api/sponsor") return sponsor(request, env);
    if (url.pathname === "/api/favicon") return favicon(request, ctx);
    if (url.pathname === "/api/sponsors") return list(env);
    if (url.pathname === "/api/dodo-webhook") return webhook(request, env);
    if (url.pathname === "/discord" || url.pathname === "/discord/") {
      const previewAgent = request.headers.get("user-agent") ?? "";
      if (UNFURL.test(previewAgent)) {
        const page = await env.ASSETS.fetch(new Request(new URL("/discord", url)));
        return new Response(page.body, {
          status: page.status,
          headers: {
            "content-type": "text/html; charset=utf-8",
            "cache-control": "public, max-age=300",
            vary: "user-agent",
          },
        });
      }
      return Response.redirect("https://discord.gg/3XFF5gFEu", 302);
    }
    const isHome = url.pathname === "/";
    const agent = request.headers.get("user-agent") ?? "";
    const wantsScript = url.pathname === "/install" || (isHome && SHELL_CLIENT.test(agent));
    if (!wantsScript) {
      const page = await env.ASSETS.fetch(request);
      if (!isHome) return page;

      const response = new Response(page.body, page);
      response.headers.append("vary", "user-agent");
      return response;
    }
    const script = await env.ASSETS.fetch(new Request(new URL("/install.sh", url), request));
    if (!script.ok) {
      return new Response("echo 'leaf install: the install script is missing from leaf.dipxsy.app' >&2; exit 1\n", {
        status: 500,
        headers: { "content-type": "text/plain; charset=utf-8" },
      });
    }
    const response = new Response(script.body, {
      headers: {
        "content-type": "text/plain; charset=utf-8",
        "cache-control": "public, max-age=300",
      },
    });
    if (isHome) response.headers.set("vary", "user-agent");
    else response.headers.set("x-robots-tag", "noindex");
    return response;
  },
};
