import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { parse as parseToml } from "vael:toml";
import { parse as parseYaml } from "vael:yaml";
import { parse as parseCsv } from "vael:csv";

test("vael:toml, vael:yaml, and vael:csv parse structured documents", () => {
  const t = parseToml("[app]\nname = 'vael'\nport = 8080\n");
  strictEqual(t.app.name, "vael");
  strictEqual(t.app.port, 8080);

  const y = parseYaml("service: api\nreplicas: 3\nfeatures:\n  - fast\n  - safe\n");
  strictEqual(y.service, "api");
  strictEqual(y.replicas, 3);
  deepStrictEqual(y.features, ["fast", "safe"]);

  const c = parseCsv("k,v\na,1\nb,2\n");
  deepStrictEqual(c, [["k", "v"], ["a", "1"], ["b", "2"]]);
});
