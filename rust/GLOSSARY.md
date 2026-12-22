# Glossary

| Original | Meaning | Rust |
|---|---|---|
| Project | A folder with canvases and assets | `model::Project` |
| CanvasDocument | One graph of nodes and edges, with a revision | `model::Canvas` |
| CanvasNode | One step: text, image, video or audio | `model::Node` |
| CanvasEdge | One node's output feeding another's input | `model::Edge` |
| Port / handle | A named input or output of a node | `ports` |
| WorkflowJob | A generation in progress | `model::Job` |
| AssetItem | A file belonging to a project | `model::Asset` |
| Provider | A service that runs models, with an API key | `model::Provider` |
| ModelDescriptor | One selectable model | `model::Model` |
| expectedRevision | Rejects a save over a newer canvas | `Api::save_edits` |
