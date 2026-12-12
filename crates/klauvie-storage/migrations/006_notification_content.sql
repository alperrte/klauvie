CREATE TABLE notification_content (
    receipt_order INTEGER PRIMARY KEY REFERENCES notifications (receipt_order) ON DELETE CASCADE,
    format INTEGER NOT NULL CHECK (format IN (1, 2)),
    truncated INTEGER NOT NULL CHECK (truncated IN (0, 1)),
    tool TEXT CHECK (length(CAST(tool AS BLOB)) BETWEEN 1 AND 64),
    operation INTEGER CHECK (operation BETWEEN 1 AND 5),
    target TEXT CHECK (length(CAST(target AS BLOB)) BETWEEN 1 AND 160),
    program TEXT CHECK (length(CAST(program AS BLOB)) BETWEEN 1 AND 32),
    detail TEXT CHECK (length(CAST(detail AS BLOB)) BETWEEN 1 AND 200),
    CHECK ((format = 2) = (tool IS NOT NULL AND operation IS NOT NULL)),
    CHECK (format = 2 OR (target IS NULL AND program IS NULL AND detail IS NULL))
) STRICT;
CREATE TABLE notification_questions (
    receipt_order INTEGER NOT NULL REFERENCES notification_content (receipt_order) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 3),
    header TEXT CHECK (length(CAST(header AS BLOB)) BETWEEN 1 AND 48),
    text TEXT NOT NULL CHECK (length(CAST(text AS BLOB)) BETWEEN 1 AND 400),
    multi_select INTEGER CHECK (multi_select IN (0, 1)),
    PRIMARY KEY (receipt_order, position)
) STRICT;
CREATE TABLE notification_question_options (
    receipt_order INTEGER NOT NULL,
    question INTEGER NOT NULL,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 3),
    label TEXT NOT NULL CHECK (length(CAST(label AS BLOB)) BETWEEN 1 AND 120),
    description TEXT CHECK (length(CAST(description AS BLOB)) BETWEEN 1 AND 240),
    PRIMARY KEY (receipt_order, question, position),
    FOREIGN KEY (receipt_order, question)
        REFERENCES notification_questions (receipt_order, position) ON DELETE CASCADE
) STRICT;
