import type { APIRoute } from "astro";
import { buildT3ProjectFileJsonSchema } from "@t3tools/shared/t3ProjectFile";
import { SITE_URL } from "../../lib/blog";

// Upstream project files written before the fork reference this schema shape.
// The route keeps the upstream name so old links still resolve.
export const prerender = true;
export const GET: APIRoute = () =>
  Response.json({
    ...buildT3ProjectFileJsonSchema(),
    $id: `${SITE_URL}/schema/upcomputer.json`,
  });
