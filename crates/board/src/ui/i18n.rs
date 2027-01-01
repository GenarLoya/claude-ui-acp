//! The texts of the board.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    En,
    Es,
}

impl Language {
    pub fn all() -> [Self; 2] {
        [Self::En, Self::Es]
    }

    /// The language of the system, or English.
    pub fn detect() -> Self {
        let tag = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| std::env::var(name).ok());
        Self::from_locale(&tag.unwrap_or_default())
    }

    pub fn from_locale(tag: &str) -> Self {
        match tag.split(['_', '-', '.', '@']).next() {
            Some("es") => Self::Es,
            _ => Self::En,
        }
    }
}

pub struct I18n {
    language: Language,
}

impl I18n {
    pub fn new(language: Language) -> Self {
        Self { language }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    /// The text of `key`, or the key itself if there is none.
    pub fn t(&self, key: &str) -> String {
        let Ok(index) = TEXTS.binary_search_by_key(&key, |(key, ..)| key) else {
            return key.to_string();
        };
        let (_, en, es) = TEXTS[index];
        match self.language {
            Language::En => en,
            Language::Es => es,
        }
        .to_string()
    }
}

/// Key, English and Spanish, sorted by key.
pub static TEXTS: &[(&str, &str, &str)] = &[
    ("action.group", "Group selection", "Agrupar"),
    ("action.ungroup", "Ungroup selection", "Desagrupar"),
    (
        "alerts.clearReset",
        "This will clear the whole canvas. Are you sure?",
        "Esto limpiará todo el lienzo. ¿Estás seguro?",
    ),
    (
        "bucketfill.noRegion",
        "Couldn't find an enclosed region to fill here.",
        "Couldn't find an enclosed region to fill here.",
    ),
    (
        "bucketfill.tooComplex",
        "This region is too complex to fill.",
        "This region is too complex to fill.",
    ),
    ("buttons.cancel", "Cancel", "Cancelar"),
    (
        "buttons.clearReset",
        "Reset the canvas",
        "Limpiar lienzo y reiniciar el color de fondo",
    ),
    ("buttons.confirm", "Confirm", "Confirmar"),
    (
        "buttons.objectsSnapMode",
        "Snap to objects",
        "Ajustar a los objetos",
    ),
    ("buttons.redo", "Redo", "Rehacer"),
    ("buttons.resetZoom", "Reset zoom", "Restablecer zoom"),
    ("buttons.undo", "Undo", "Deshacer"),
    ("buttons.zenMode", "Zen mode", "Modo Zen"),
    ("buttons.zoomIn", "Zoom in", "Acercarse"),
    ("buttons.zoomOut", "Zoom out", "Alejarse"),
    ("chat.aiBeta", "AI Beta", "Beta de IA"),
    (
        "chat.errors.mermaidParseError",
        "Mermaid syntax error",
        "Error de sintaxis de Mermaid",
    ),
    (
        "chat.inputPlaceholder",
        "Start typing your diagram idea here... ({{shortcut}} for new line)",
        "Empieza a escribir tu idea de diagrama aquí... ({{shortcut}} para una nueva línea)",
    ),
    ("clearCanvasDialog.title", "Clear canvas", "Borrar lienzo"),
    ("colorPicker.colors", "Colors", "Colores"),
    ("colorPicker.hexCode", "Hex code", "Código Hexadecimal"),
    (
        "colorPicker.mostUsedCustomColors",
        "Most used custom colors",
        "Colores personalizados más utilizados",
    ),
    (
        "colorPicker.noShades",
        "No shades available for this color",
        "No hay sombras disponibles para este color",
    ),
    ("colorPicker.shades", "Shades", "Sombras"),
    (
        "commandPalette.recents",
        "Recently used",
        "Usado recientemente",
    ),
    (
        "commandPalette.search.noMatch",
        "No matching commands...",
        "No hay comandos coincidentes...",
    ),
    (
        "commandPalette.search.placeholder",
        "Search menus, commands, and discover hidden gems",
        "Busca menús, comandos y descubre gemas ocultas",
    ),
    ("commandPalette.shortcuts.close", "Close", "Cerrar"),
    ("commandPalette.shortcuts.confirm", "Confirm", "Confirmar"),
    ("commandPalette.shortcuts.select", "Select", "Seleccionar"),
    (
        "commandPalette.title",
        "Command palette",
        "Paleta de comandos",
    ),
    ("ctx.bringFront", "Bring to front", "Traer al frente"),
    ("ctx.copy", "Copy", "Copiar"),
    ("ctx.delete", "Delete", "Eliminar"),
    ("ctx.duplicate", "Duplicate", "Duplicar"),
    ("ctx.paste", "Paste", "Pegar"),
    ("ctx.sendBack", "Send to back", "Enviar al fondo"),
    ("find.noResults", "No results", "Sin resultados"),
    (
        "find.placeholder",
        "Find text on canvas",
        "Buscar texto en el lienzo",
    ),
    (
        "fontList.availableFonts",
        "Available fonts",
        "Fuentes disponibles",
    ),
    (
        "fontList.empty",
        "No fonts found",
        "No se han encontrado fuentes",
    ),
    ("fontList.sceneFonts", "In this scene", "En esta escena"),
    ("helpDialog.click", "click", "clic"),
    ("helpDialog.drag", "drag", "arrastrar"),
    ("helpDialog.editor", "Editor", "Editor"),
    ("helpDialog.or", "or", "o"),
    (
        "helpDialog.shortcuts",
        "Keyboard shortcuts",
        "Atajos del teclado",
    ),
    (
        "helpDialog.textFinish",
        "Finish editing (text editor)",
        "Finalizar edición (editor de texto)",
    ),
    ("helpDialog.title", "Help", "Ayuda"),
    ("helpDialog.tools", "Tools", "Herramientas"),
    ("helpDialog.view", "View", "Vista"),
    (
        "helpDialog.zoomToFit",
        "Zoom to fit all elements",
        "Ajustar la vista para mostrar todos los elementos",
    ),
    (
        "helpDialog.zoomToSelection",
        "Zoom to selection",
        "Ampliar selección",
    ),
    (
        "hint.moveCanvas",
        "To move canvas, hold {{Scroll wheel}} or {{Space}} while dragging, or use the hand tool",
        "Para mover el lienzo, mantén pulsada la {{rueda del ratón}} o {{espacio}} mientras arrastras, o usa la herramienta mano",
    ),
    ("keys.enter", "Enter", "Enter"),
    ("labels.actions", "Actions", "Acciones"),
    ("labels.align", "Align", "Alinear"),
    ("labels.arrowheads", "Arrowheads", "Puntas de flecha"),
    ("labels.background", "Background", "Fondo"),
    (
        "labels.canvasBackground",
        "Canvas background",
        "Fondo del lienzo",
    ),
    (
        "labels.changeBackground",
        "Change background color",
        "Cambiar el color de fondo",
    ),
    (
        "labels.changeStroke",
        "Change stroke color",
        "Cambiar el color del trazo",
    ),
    ("labels.copy", "Copy", "Copiar"),
    (
        "labels.copyAsPng",
        "Copy to clipboard as PNG",
        "Copiar al portapapeles como PNG",
    ),
    (
        "labels.copyAsSvg",
        "Copy to clipboard as SVG",
        "Copiar al portapapeles como SVG",
    ),
    (
        "labels.copySource",
        "Copy source to clipboard",
        "Copiar fuente al portapapeles",
    ),
    ("labels.cut", "Cut", "Cortar"),
    ("labels.delete", "Delete", "Borrar"),
    ("labels.duplicateSelection", "Duplicate", "Duplicar"),
    ("labels.edges", "Edges", "Bordes"),
    ("labels.fill", "Fill", "Rellenar"),
    ("labels.group", "Group selection", "Agrupar selección"),
    ("labels.layers", "Layers", "Capas"),
    (
        "labels.link.empty",
        "No link is set",
        "No se ha establecido un enlace",
    ),
    (
        "labels.link.hint",
        "Type or paste your link here",
        "Escribe o pega tu enlace aquí",
    ),
    ("labels.moveCanvas", "Move canvas", "Mover el lienzo"),
    (
        "labels.multiSelect",
        "Add element to selection",
        "Añadir elemento a la selección",
    ),
    ("labels.opacity", "Opacity", "Opacidad"),
    ("labels.paste", "Paste", "Pegar"),
    ("labels.selectAll", "Select all", "Seleccionar todo"),
    ("labels.sloppiness", "Sloppiness", "Estilo de trazo"),
    ("labels.strokeStyle", "Stroke style", "Estilo del trazo"),
    ("labels.strokeWidth", "Stroke width", "Grosor del trazo"),
    (
        "labels.textToDiagram",
        "Text to diagram",
        "Texto a diagrama",
    ),
    ("labels.toggleGrid", "Toggle grid", "Alternar rejilla"),
    (
        "labels.ungroup",
        "Ungroup selection",
        "No agrupar selección",
    ),
    ("labels.viewMode", "View mode", "Modo presentación"),
    (
        "labels.zoomToFit",
        "Zoom to fit all elements",
        "Zoom para mostrar todos los elementos",
    ),
    (
        "labels.zoomToFitSelection",
        "Zoom to fit selection",
        "Zoom para ajustar la selección",
    ),
    (
        "library.empty",
        "No reusable items yet.",
        "Tu biblioteca está vacía",
    ),
    ("mermaid.button", "Insert", "Insertar"),
    (
        "mermaid.description",
        "Currently only <flowchartLink>Flowchart</flowchartLink>, <sequenceLink>Sequence</sequenceLink>, <classLink>Class</classLink>, and <erdLink>Entity Relationship</erdLink> Diagrams are supported. The other types will be rendered as image in Excalidraw.",
        "Actualmente solo se admiten los diagramas de <flowchartLink>Flujo</flowchartLink>, <sequenceLink>Secuencia</sequenceLink>, <classLink>Clase</classLink> y <erdLink>Entidad-Relación</erdLink>. Los demás tipos se renderizarán como imagen en Excalidraw.",
    ),
    (
        "mermaid.inputPlaceholder",
        "Write Mermaid diagram definition here...",
        "Escribe aquí la definición del diagrama Mermaid...",
    ),
    ("mermaid.label", "Mermaid", "Mermaid"),
    ("panel.layers", "Layers", "Capas"),
    ("quickSearch.placeholder", "Quick search", "Búsqueda rápida"),
    ("search.title", "Find on canvas", "Encontrar en lienzo"),
    (
        "stats.fullTitle",
        "Canvas & Shape properties",
        "Propiedades del Lienzo y Forma",
    ),
    ("stats.selectedType", "Type", "Tipo"),
    ("stats.shapes", "Shapes", "Formas"),
    ("stats.title", "Properties", "Propiedades"),
    (
        "status.unavailable",
        "Needs the Excalidraw backend — not available in this build",
        "Requiere el backend de Excalidraw — no disponible en esta compilación",
    ),
    ("toolBar.arrow", "Arrow", "Flecha"),
    ("toolBar.bucketfill", "Bucket fill", "Bucket fill"),
    ("toolBar.diamond", "Diamond", "Diamante"),
    ("toolBar.ellipse", "Ellipse", "Elipse"),
    ("toolBar.eraser", "Eraser", "Borrar"),
    ("toolBar.frame", "Frame tool", "Herramienta Estructura"),
    ("toolBar.freedraw", "Draw", "Dibujar"),
    (
        "toolBar.hand",
        "Hand (panning tool)",
        "Mano (herramienta de panorama)",
    ),
    ("toolBar.image", "Insert image", "Insertar imagen"),
    ("toolBar.laser", "Laser pointer", "Puntero láser"),
    ("toolBar.line", "Line", "Línea"),
    (
        "toolBar.lock",
        "Keep selected tool active after drawing",
        "Mantener la herramienta seleccionada activa después de dibujar",
    ),
    ("toolBar.rectangle", "Rectangle", "Rectángulo"),
    ("toolBar.selection", "Selection", "Selección"),
    ("toolBar.stickynote", "Sticky note", "Sticky note"),
    ("toolBar.text", "Text", "Texto"),
    ("toolbar.bucketFill", "Bucket fill", "Bucket fill"),
    ("toolbar.embed", "Web Embed", "Incrustar Web"),
    ("toolbar.frame", "Frame tool", "Herramienta Estructura"),
    ("toolbar.generate", "Generate", "Generate"),
    ("toolbar.image", "Insert image", "Insertar imagen"),
    ("toolbar.laser", "Laser pointer", "Puntero láser"),
    ("toolbar.lasso", "Lasso selection", "Selección de lazo"),
    (
        "toolbar.mermaid",
        "Mermaid to Excalidraw",
        "Mermaid a Excalidraw",
    ),
    (
        "welcomeScreen.defaults.helpHint",
        "Shortcuts & help",
        "Atajos y ayuda",
    ),
];
