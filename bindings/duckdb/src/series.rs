//! `occura_between(format, text, start, end)`: the occurrences of one
//! schedule in a window, one per row and without a limit on their number.
use crate::columns;
use duckdb_neo::{
    DuckDBType, FromValue, Result,
    bind_arguments::BindArguments,
    connection::Context,
    data_chunk::DataChunk,
    error::Error,
    extension::Extension,
    signature::{FunctionDocumentationBuilder, FunctionParameter, SignatureBuilder},
    table_function::{
        BindFunctionHandle, ExecColumnInfo, InitColumnData, TableFunctionBuilder,
        TableFunctionCallbacks,
    },
    types::TimestampTzValue,
};
use occura_host::{Format, Handle, NamedPolicy, Stop, open};

/// At most the rows of one chunk.
const PAGE: u32 = 2_048;

struct Between;

struct Bound {
    schedule: Handle,
    start: i64,
    end: i64,
    effort: u32,
}

/// Where the scan is.
enum Position {
    Start,
    After(i64),
    End,
}

/// One schedule has no row to put a status in, so it fails the query.
fn failed(stop: Stop) -> Error {
    Error::invalid_input(format!("occura_between: {stop}"))
}

fn optional<T: FromValue>(arguments: &BindArguments<'_>, i: usize) -> Result<Option<T>> {
    let argument = arguments.arg(i)?;
    argument
        .resolved_value::<T>()?
        .ok_or_else(|| Error::invalid_input("occura_between: every argument must be constant"))
}

fn required<T: FromValue>(arguments: &BindArguments<'_>, i: usize) -> Result<T> {
    optional(arguments, i)?
        .ok_or_else(|| Error::invalid_input(format!("occura_between: argument {} is NULL", i + 1)))
}

impl TableFunctionCallbacks for Between {
    type BindData = Bound;
    type LocalState = Position;
    type GlobalState = ();

    fn bind(
        &self,
        context: &Context,
        arguments: BindArguments<'_>,
        result: BindFunctionHandle<'_>,
    ) -> Result<Bound> {
        result.add_result_column("instant", &TimestampTzValue::logical_type(context)?)?;
        let format: String = required(&arguments, 0)?;
        let text: String = required(&arguments, 1)?;
        let start = columns::ceil(required(&arguments, 2)?);
        let end = columns::ceil(required(&arguments, 3)?);
        let zone: Option<String> = optional(&arguments, 4)?;
        let dtstart: Option<String> = optional(&arguments, 5)?;
        let policy: Option<String> = optional(&arguments, 6)?;
        let length: Option<String> = optional(&arguments, 7)?;
        let effort = required(&arguments, 8)?;
        let schedule = Format::from_name(&format).and_then(|format| {
            let policy = policy.as_deref().map(NamedPolicy::from_name).transpose()?;
            open(
                format,
                &text,
                dtstart.as_deref(),
                zone.as_deref(),
                policy,
                length.as_deref(),
            )
        });
        Ok(Bound {
            schedule: schedule.map_err(failed)?,
            start,
            end,
            effort,
        })
    }

    fn init_local_state(
        &self,
        _: &Context,
        _: &Bound,
        _: Option<&()>,
        _: InitColumnData<'_>,
    ) -> Result<Option<Position>> {
        Ok(Some(Position::Start))
    }

    fn exec(
        &self,
        _: &Context,
        bound: &Bound,
        position: Option<&mut Position>,
        _: Option<&()>,
        output: &mut DataChunk<'_>,
        _: ExecColumnInfo<'_>,
    ) -> Result<()> {
        let position = position.ok_or_else(|| Error::internal("occura_between: no state"))?;
        let Bound {
            schedule,
            start,
            end,
            effort,
        } = bound;
        let page = match *position {
            Position::Start => schedule.between(*start, *end, PAGE, *effort),
            Position::After(last) => schedule.resume(*start, *end, last, PAGE, *effort),
            Position::End => return Ok(()),
        };
        let page = page.map_err(failed)?;
        *position = page.more.map_or(Position::End, Position::After);
        let mut instant = output.get_vector_at_mut::<TimestampTzValue>(0)?;
        instant.set_size(page.items.len())?;
        let mut out = instant.writer()?;
        for (i, &unix) in page.items.iter().enumerate() {
            out.set(i, &columns::timestamp(unix))?;
        }
        Ok(())
    }
}

pub fn register(extension: &Extension) -> Result<()> {
    let signature = SignatureBuilder::new()
        .param(FunctionParameter::new::<String>("format"))
        .param(FunctionParameter::new::<String>("schedule"))
        .param(FunctionParameter::new::<TimestampTzValue>("window_start"))
        .param(FunctionParameter::new::<TimestampTzValue>("window_end"));
    let docs = FunctionDocumentationBuilder::new()
        .description("One row for each occurrence of one schedule in [window_start, window_end).")
        .add_example(
            "",
            "FROM occura_between('cron-kubernetes', '0 9 * * *', now(), now() + INTERVAL 7 DAY)",
        )
        .add_category("occura");
    let signature = columns::options(signature).documentation(docs);
    TableFunctionBuilder::new("occura_between", signature, Between).register(extension)
}
