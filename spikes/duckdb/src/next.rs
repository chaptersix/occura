//! `occura_next(format, text, after)`: the next occurrence of each row.
use crate::columns::{self, Columns};
use crate::generated::NextRow;
use duckdb_neo::{
    DuckDBType, Result,
    connection::Context,
    data_chunk::VectorCollection,
    enums::FunctionProperty,
    extension::Extension,
    scalar::{ScalarCallbacks, ScalarFunctionBuilder},
    signature::{FunctionDocumentationBuilder, FunctionParameter, SignatureBuilder},
    types::TimestampTzValue,
    vector::{RowWriter, Unknown, Vector},
};
use occura_host::{After, Answers, Effort, Status};

struct Next {
    /// Answer every row with its own cursor instead of asking Occura. This
    /// leaves the cost of DuckDB and of moving the columns.
    control: bool,
}

impl ScalarCallbacks for Next {
    type BindData = ();
    type InitData = ();

    fn exec(
        &self,
        _: &Context,
        _: Option<&()>,
        _: Option<&mut ()>,
        input: &mut VectorCollection,
        output: Vector<'_, Unknown>,
    ) -> Result<()> {
        let after = input.get_vector_at::<TimestampTzValue>(2)?.reader()?;
        let effort = input.get_vector_at::<u32>(6)?.reader()?;
        let present = |i| matches!((after.get(i), effort.get(i)), (Ok(Some(_)), Ok(Some(_))));
        let columns = Columns::read(input, 3, present)?;
        let n = columns.row.len();
        let (mut cursor, mut limit) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for &i in &columns.row {
            cursor.push(after.get(i)?.map_or(0, |t| columns::floor(*t)));
            limit.push(effort.get(i)?.map_or(0, |e| *e));
        }

        let (mut status, mut reason, mut unix) = (vec![0; n], vec![0; n], vec![0; n]);
        let rows = columns.rows();
        let mut from = 0;
        while from < n && !self.control {
            let to = columns::run(from, n, |i| limit[i]);
            let mut out = Answers {
                status: &mut status[from..to],
                reason: &mut reason[from..to],
                unix: &mut unix[from..to],
            };
            let effort = Effort {
                row: limit[from],
                call: u64::MAX,
            };
            let rest = rows.next(from..to, After::Each(&cursor[from..to]), effort, &mut out);
            assert_eq!(rest, Ok(None), "the slices fit and the call has no limit");
            from = to;
        }
        if self.control {
            unix.copy_from_slice(&cursor);
        }

        let mut output = output.cast::<NextRow>()?;
        output.set_size(input.row_count()?)?;
        let mut out = output.row_writer()?;
        let mut done = 0;
        for (i, &row) in columns.row.iter().enumerate() {
            for skipped in done..row {
                out.set_null(skipped)?;
            }
            done = row + 1;
            if status[i] == Status::Ok.code() {
                out.instant.set(row, &columns::timestamp(unix[i]))?;
            } else {
                out.instant.set_null(row)?;
            }
            out.status.set(row, columns::status(status[i]))?;
            out.reason.set(row, &reason[i])?;
            match reason[i] {
                0 => out.message.set_null(row)?,
                _ => {
                    let text = columns.message(i, |h| h.next(cursor[i], limit[i]));
                    out.message.set_option(row, text.as_deref())?;
                }
            }
            out.set_valid(row)?;
        }
        for skipped in done..out.len() {
            out.set_null(skipped)?;
        }
        Ok(())
    }
}

pub fn register(extension: &Extension) -> Result<()> {
    for (name, control) in [("occura_next", false), ("occura_next_control", true)] {
        let signature = SignatureBuilder::new()
            .param(FunctionParameter::new::<String>("format"))
            .param(FunctionParameter::new::<String>("schedule"))
            .param(FunctionParameter::new::<TimestampTzValue>("after"));
        let docs = FunctionDocumentationBuilder::new()
            .description("The first occurrence strictly after an instant, with a status.")
            .add_example(
                "",
                "occura_next('cron-kubernetes', '0 9 * * 1-5', now(), zone := 'Europe/London')",
            )
            .add_category("occura");
        let signature = columns::options(signature)
            .return_type(NextRow::logical_type(extension)?)
            .documentation(docs);
        ScalarFunctionBuilder::new(name, signature, Next { control })
            .set_property(FunctionProperty::HasSpecialNullHandling(true))
            .register(extension)?;
    }
    Ok(())
}
