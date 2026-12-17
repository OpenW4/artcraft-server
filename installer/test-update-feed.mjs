import { createServer } from "node:http";
import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { join, resolve } from "node:path";

const directory = resolve(process.argv[2]);
createServer(async (req, res) => {
  const name = req.url.slice(1);
  if (req.method !== "GET" || !/^(?:latest-x64\.json|[a-z\d.-]+\.msi)$/i.test(name)) {
    res.writeHead(404).end();
    return;
  }
  const path = join(directory, name);
  try {
    const { size } = await stat(path);
    res.writeHead(200, { "Content-Length": size });
    createReadStream(path).on("error", () => res.destroy()).pipe(res);
  } catch {
    res.writeHead(404).end();
  }
}).listen(47853, "127.0.0.1");

