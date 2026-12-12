//! The question and permission content shown with a notification (migration 006).
//!
//! Content is stored in relational columns, never as a raw provider payload, and is deleted
//! together with its notification by `ON DELETE CASCADE`, so retention and Delete All cover it.

use klauvie_domain::{
    AttentionContent,
    content::{
        ContentText, MAX_DETAIL_BYTES, MAX_HEADER_BYTES, MAX_LABEL_BYTES,
        MAX_OPTION_DESCRIPTION_BYTES, MAX_PROGRAM_BYTES, MAX_QUESTION_BYTES, MAX_TARGET_BYTES,
        MAX_TOOL_BYTES, PermissionOperation, PermissionSummary, Question, QuestionOption,
        QuestionSet,
    },
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{Result, StorageError, StoredNotification, WriteTransaction, values::cursor};

const QUESTIONS: i64 = 1;
const PERMISSION: i64 = 2;

impl WriteTransaction<'_> {
    /// Stores the content of a notification inserted in this transaction. The notification
    /// must be a question for question content and a permission for a permission summary.
    pub fn insert_notification_content(
        &self,
        receipt_order: i64,
        content: &AttentionContent,
    ) -> Result<()> {
        let receipt = cursor(Some(receipt_order))?;
        let format = match content {
            AttentionContent::Questions(_) => QUESTIONS,
            AttentionContent::Permission(_) => PERMISSION,
        };
        let (truncated, tool, operation, target, program, detail) = match content {
            AttentionContent::Questions(set) => (set.truncated(), None, None, None, None, None),
            AttentionContent::Permission(summary) => (
                summary.truncated,
                Some(summary.tool.as_str()),
                Some(encode_operation(summary.operation)),
                text(summary.target.as_ref()),
                text(summary.program.as_ref()),
                text(summary.detail.as_ref()),
            ),
        };
        // The notification kind codes match the attention codes: 1 question, 2 permission.
        let inserted = self.connection.execute(
            "INSERT INTO notification_content
                (receipt_order, format, truncated, tool, operation, target, program, detail)
             SELECT receipt_order, ?2, ?3, ?4, ?5, ?6, ?7, ?8 FROM notifications
             WHERE receipt_order = ?1 AND kind = ?2",
            params![
                receipt, format, truncated, tool, operation, target, program, detail
            ],
        )?;
        if inserted != 1 {
            return Err(StorageError::InvalidInput(
                "notification content association",
            ));
        }
        let AttentionContent::Questions(set) = content else {
            return Ok(());
        };
        let mut question_insert = self.connection.prepare_cached(
            "INSERT INTO notification_questions (receipt_order, position, header, text, multi_select)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut option_insert = self.connection.prepare_cached(
            "INSERT INTO notification_question_options
                (receipt_order, question, position, label, description)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (position, question) in (0_i64..).zip(set.questions()) {
            question_insert.execute(params![
                receipt,
                position,
                text(question.header()),
                question.text().as_str(),
                question.multi_select()
            ])?;
            for (index, option) in (0_i64..).zip(question.options()) {
                option_insert.execute(params![
                    receipt,
                    position,
                    index,
                    option.label.as_str(),
                    text(option.description.as_ref())
                ])?;
            }
        }
        Ok(())
    }
}

/// Loads the stored content of each notification; one without content keeps `None`.
pub(crate) fn attach(connection: &Connection, records: &mut [StoredNotification]) -> Result<()> {
    for record in records {
        record.content = load(connection, record.receipt_order)?;
    }
    Ok(())
}

type Header = (
    i64,
    bool,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn load(connection: &Connection, receipt_order: i64) -> Result<Option<AttentionContent>> {
    let header: Option<Header> = connection
        .prepare_cached(
            "SELECT format, truncated, tool, operation, target, program, detail
             FROM notification_content WHERE receipt_order = ?1",
        )?
        .query_row([receipt_order], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        })
        .optional()?;
    let Some((format, truncated, tool, operation, target, program, detail)) = header else {
        return Ok(None);
    };
    let content = match format {
        QUESTIONS => {
            AttentionContent::Questions(load_questions(connection, receipt_order, truncated)?)
        }
        PERMISSION => AttentionContent::Permission(PermissionSummary {
            tool: tool
                .and_then(|tool| ContentText::identifier(&tool, MAX_TOOL_BYTES))
                .ok_or(StorageError::InvalidSchema)?,
            operation: decode_operation(operation.ok_or(StorageError::InvalidSchema)?)?,
            target: stored(target, MAX_TARGET_BYTES)?,
            program: program
                .map(|program| {
                    ContentText::identifier(&program, MAX_PROGRAM_BYTES)
                        .ok_or(StorageError::InvalidSchema)
                })
                .transpose()?,
            detail: stored(detail, MAX_DETAIL_BYTES)?,
            truncated,
        }),
        _ => return Err(StorageError::InvalidSchema),
    };
    Ok(Some(content))
}

fn load_questions(
    connection: &Connection,
    receipt_order: i64,
    truncated: bool,
) -> Result<QuestionSet> {
    let mut options = connection.prepare_cached(
        "SELECT label, description FROM notification_question_options
         WHERE receipt_order = ?1 AND question = ?2 ORDER BY position",
    )?;
    let mut statement = connection.prepare_cached(
        "SELECT position, header, text, multi_select FROM notification_questions
         WHERE receipt_order = ?1 ORDER BY position",
    )?;
    let mut rows = statement.query([receipt_order])?;
    let mut questions = Vec::new();
    while let Some(row) = rows.next()? {
        let position: i64 = row.get(0)?;
        let mut choices = Vec::new();
        let mut option_rows = options.query(params![receipt_order, position])?;
        while let Some(option) = option_rows.next()? {
            choices.push(QuestionOption {
                label: stored(Some(option.get(0)?), MAX_LABEL_BYTES)?
                    .ok_or(StorageError::InvalidSchema)?,
                description: stored(option.get(1)?, MAX_OPTION_DESCRIPTION_BYTES)?,
            });
        }
        let text =
            stored(Some(row.get(2)?), MAX_QUESTION_BYTES)?.ok_or(StorageError::InvalidSchema)?;
        let header = stored(row.get(1)?, MAX_HEADER_BYTES)?;
        questions.push(Question::new(header, text, choices, row.get(3)?).0);
    }
    QuestionSet::new(questions, truncated).ok_or(StorageError::InvalidSchema)
}

/// Stored text was cleaned and bounded when it was written; it is checked again on reading.
fn stored(text: Option<String>, max: usize) -> Result<Option<ContentText>> {
    text.map(|text| {
        ContentText::bounded(&text, max)
            .map(|(text, _)| text)
            .ok_or(StorageError::InvalidSchema)
    })
    .transpose()
}

fn text(text: Option<&ContentText>) -> Option<&str> {
    text.map(ContentText::as_str)
}

fn encode_operation(operation: PermissionOperation) -> i64 {
    match operation {
        PermissionOperation::Command => 1,
        PermissionOperation::FileEdit => 2,
        PermissionOperation::FileRead => 3,
        PermissionOperation::Search => 4,
        PermissionOperation::Other => 5,
    }
}

fn decode_operation(code: i64) -> Result<PermissionOperation> {
    Ok(match code {
        1 => PermissionOperation::Command,
        2 => PermissionOperation::FileEdit,
        3 => PermissionOperation::FileRead,
        4 => PermissionOperation::Search,
        5 => PermissionOperation::Other,
        _ => return Err(StorageError::InvalidSchema),
    })
}
