# {{ f.name }}

> {{ f.tagline }}

{{ f.what }}

## What it gives you

{% for p in f.points %}- **{{ p.title }}**: {{ p.text }}
{% endfor %}
## Why use it

{{ f.problem }}

{% for r in f.reasons %}- {{ r.text }}
{% endfor %}
## Where to find it

- Source: {{ f.source }}
{% for m in f.mirrors %}- {{ m.name }}: {{ m.url }}
{% endfor %}- Family: {{ f.family_title }} ({{ f.family_url }})

## Contact

{% for c in f.contact.all %}- {{ c.label }}: {{ c.text }}
{% endfor %}
## For AI agents

The MCP endpoint {{ f.mcp_url }} answers `what`, `apply` (how to install and use it, with proven steps), `where`, `contact` and `facts`.
