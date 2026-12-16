"""Make the topic map the agent's `topic` lookup reads (`topics.json`, beside `catalog.json` in
the library's folder) from the original's `data/loci.yaml`.

    python3 st_topics.py <the original's data/loci.yaml> <library folder>/topics.json

The topic map is the original's own writing, so like the catalog it is kept with the library and
out of git."""
import json, sys, yaml

doc = yaml.safe_load(open(sys.argv[1]))
keep = ("id", "name", "definition", "synonyms", "excludes")
loci = [{"id": l["id"], "name": l["name"], "topics": [{k: t[k] for k in keep if k in t} for t in l["topics"]]} for l in doc["loci"]]
json.dump({"loci": loci}, open(sys.argv[2], "w"), ensure_ascii=False, indent=1)
print(sum(len(l["topics"]) for l in loci), "topics in", len(loci), "loci")
