# Kairo — diagrams in markdown

Click the **Eye** button to open a live preview in another column. Edit this file
and the preview updates as you type — no save needed.

## Mermaid block

```mermaid
sequenceDiagram
    participant User
    participant Kairo
    participant Engine
    User->>Kairo: edit markdown
    Kairo->>Engine: render fenced block
    Engine-->>Kairo: SVG
    Kairo-->>User: live preview
```

## PlantUML block

The `@startuml` / `@enduml` envelope is optional — Kairo adds it when omitted.

```plantuml
skinparam monochrome false
class Pane {
  +tabs: Tab[]
  +activeTabId
}
class Tab {
  +path
  +mode: source | preview
}
Pane "1" *-- "many" Tab
```

## Regular markdown still works

- lists
- **bold**, _italic_, `inline code`

| Engine | Extensions | In markdown |
|---|---|---|
| PlantUML | `.puml`, `.plantuml`, `.iuml` | ```` ```plantuml ```` |
| Mermaid | `.mmd`, `.mermaid` | ```` ```mermaid ```` |
