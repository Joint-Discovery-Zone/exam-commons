use super::*;
use exam_commons_domain::*;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    info(title = "Exam Commons API", version = "1.0.0"),
    components(schemas(
        QuestionNode,
        QuestionContent,
        PaperContent,
        PaperStatistics,
        SolutionContent,
        PublicationStatus,
        PaperKind,
        CourseInput,
        CourseTerm,
        DepartmentInput,
        activity::ProgressInput,
        assignments::AssignmentInput,
        assignments::AssignmentItem,
        self_tests::SelfTestInput,
        self_tests::SelfTestItem,
        self_tests::SelfTestItemMark,
        self_tests::ResponseAnswer,
        self_tests::GradeInput,
        versions::SolutionWarning,
        self_tests::GradeResult,
        self_tests::ScoreSummary,
        InstitutionInput,
        versions::NewQuestion,
        versions::Appearance,
        Role,
        UserStatus,
        TagInput,
        SourceInput,
        ReviewInput,
        RelationInput,
        AssetInput,
        ExternalAssetInput,
        ProfileInput
    ))
)]
struct ApiDoc;

fn schema(name: &str) -> Value {
    json!({"$ref":format!("#/components/schemas/{name}")})
}

fn uuid() -> Value {
    json!({"type":"string","format":"uuid"})
}

fn properties(required: &[&str], fields: Value) -> Value {
    json!({"type":"object","properties":fields,"required":required})
}

fn operation(
    summary: &str,
    success: &str,
    description: &str,
    output: Value,
    request: Option<Value>,
    protected: bool,
) -> Value {
    let mut method = json!({
        "summary":summary,
        "responses":{
            "400":{"description":"Malformed request"},
            "401":{"description":"Invalid or missing access token"},
            "403":{"description":"Insufficient permissions"},
            "404":{"description":"Resource missing or not visible"},
            "409":{"description":"Conflicting change or duplicate identity"},
            "422":{"description":"Invalid request data"},
            "503":{"description":"A required service is unavailable"}
        },
        "security": if protected {json!([{"supabase":[]}])} else {json!([{},{"supabase":[]}])}
    });
    method["responses"][success] =
        json!({"description":description,"content":{"application/json":{"schema":output}}});
    if let Some(request) = request {
        method["requestBody"] =
            json!({"required":true,"content":{"application/json":{"schema":request}}});
    }
    method
}

fn path_id(name: &str) -> Value {
    json!({"in":"path","name":name,"required":true,"schema":uuid()})
}

fn array(item: Value) -> Value {
    json!({"type":"array","items":item})
}

pub async fn openapi() -> Json<Value> {
    Json(document())
}

pub fn document() -> Value {
    let mut doc = json!(ApiDoc::openapi());
    // Input structs embedded in broader records use allOf. Their fields
    // cannot independently reject the revision or entity metadata.
    for name in [
        "PaperContent",
        "SolutionContent",
        "TagInput",
        "SourceInput",
        "ReviewInput",
        "RelationInput",
        "AssetInput",
    ] {
        if let Some(schema) = doc["components"]["schemas"][name].as_object_mut() {
            schema.remove("additionalProperties");
        }
    }
    doc["components"]["securitySchemes"] =
        json!({"supabase":{"type":"http","scheme":"bearer","bearerFormat":"JWT"}});
    let string = json!({"type":"string"});
    let nullable_string = json!({"type":["string","null"]});
    let object = json!({"type":"object"});
    let periods = json!({"type":"string","description":"Comma-separated course periods, e.g. 2025-Fall,2026-Spring"});
    let params = [
        ("q", string.clone()),
        ("course", string.clone()),
        ("course_id", uuid()),
        (
            "year",
            json!({"type":"integer","minimum":1000,"maximum":9999,"description":"Course calendar year"}),
        ),
        ("term", schema("CourseTerm")),
        ("periods", periods.clone()),
        (
            "include_history",
            json!({"type":"boolean","default":false,"description":"Include offerings with the same name or non-null code as course_id"}),
        ),
        ("paper_kind", schema("PaperKind")),
        (
            "paper_kinds",
            json!({"type":"string","description":"Comma-separated paper categories"}),
        ),
        (
            "publication_statuses",
            json!({"type":"string","description":"Comma-separated publication statuses"}),
        ),
        ("question_revision_id", uuid()),
        ("target_id", uuid()),
        ("tag_id", uuid()),
        ("owner_id", uuid()),
        ("include_drafts", json!({"type":"boolean","default":true})),
        ("offset", json!({"type":"integer","minimum":0})),
        (
            "limit",
            json!({"type":"integer","minimum":1,"maximum":100,"default":30}),
        ),
    ];
    let query: Vec<_> = params
        .into_iter()
        .map(|(name, schema)| json!({"in":"query","name":name,"schema":schema}))
        .collect();
    let paths = doc["paths"].as_object_mut().expect("Utoipa paths object");
    let assignment_fields = json!({
        "id":uuid(), "created_by":uuid(), "name":string.clone(),
        "course_id":uuid(),
        "is_public":{"type":"boolean"},
        "created_at":{"type":"string","format":"date-time"},
        "updated_at":{"type":"string","format":"date-time"}
    });
    let assignment_summary = properties(
        &[
            "id",
            "created_by",
            "name",
            "course_id",
            "is_public",
            "created_at",
            "updated_at",
        ],
        assignment_fields,
    );
    let assignment_detail = json!({"allOf":[assignment_summary.clone(), properties(
        &["body","items","source_ids"], json!({"body":string.clone(),"items":array(schema("AssignmentItem")),"source_ids":array(uuid())}),
    )]});
    paths.insert("/api/v1/assignments".into(), json!({
        "get":{ "parameters":[
            {"in":"query","name":"q","schema":{"type":"string"}},
            {"in":"query","name":"course_id","schema":uuid(),"description":"Match offerings in the same institution and department by name or non-null code"},
            {"in":"query","name":"periods","schema":periods},
            {"in":"query","name":"mine","schema":{"type":"boolean"},"description":"List only the authenticated user's assignments, including private ones"},
            {"in":"query","name":"limit","schema":{"type":"integer"}},
            {"in":"query","name":"offset","schema":{"type":"integer"}}
        ], "summary":"List public or owned assignments", "security":[{},{"supabase":[]}],
        "responses": operation("List assignments","200","Assignment page",
            properties(&["items","next_offset"],json!({"items":array(assignment_summary),
              "next_offset":{"type":["integer","null"]}})), None,false)["responses"] },
        "post":operation("Create an assignment","201","Assignment",assignment_detail.clone(),Some(schema("AssignmentInput")),true)
    }));
    let visibility = properties(&["is_public"], json!({"is_public":{"type":"boolean"}}));
    paths.insert("/api/v1/assignments/{id}/visibility".into(), json!({
        "parameters":[path_id("id")],
        "put":operation("Set own assignment visibility","200","Visibility",visibility.clone(),Some(visibility),true)
    }));
    let mut delete_assignment = operation(
        "Delete own assignment",
        "204",
        "Deleted",
        Value::Null,
        None,
        true,
    );
    delete_assignment["responses"]["204"] = json!({"description":"Deleted"});
    paths.insert("/api/v1/assignments/{id}".into(), json!({
        "parameters":[path_id("id")],
        "get":operation("Read a visible assignment","200","Assignment",assignment_detail.clone(),None,false),
        "put":operation("Replace own assignment","200","Assignment",assignment_detail,Some(schema("AssignmentInput")),true),
        "delete":delete_assignment
    }));
    let mut revisions = Vec::new();
    for (kind, name) in [
        ("questions", "QuestionNode"),
        ("papers", "PaperContent"),
        ("solutions", "SolutionContent"),
        ("tags", "TagInput"),
        ("sources", "SourceInput"),
        ("reviews", "ReviewInput"),
        ("question-relations", "RelationInput"),
        ("assets", "AssetInput"),
    ] {
        let path = format!("/api/v1/{kind}");
        let detail_path = format!("{path}/{{id}}");
        let versioned = records::versioned(kind);
        let revision_name = match kind {
            "questions" => "question_id",
            "papers" => "paper_id",
            _ => "solution_id",
        };
        let mut revision_fields = json!({
            "id":uuid(),"version":{"type":"integer"},"created_by":uuid(),
            "created_at":{"type":"string","format":"date-time"},"change_summary":nullable_string
        });
        revision_fields[revision_name] = uuid();
        let revision = if kind == "questions" {
            revision_fields["content"] = schema(name);
            properties(
                &["id", "version", "created_by", "question_id", "content"],
                revision_fields,
            )
        } else {
            revision_fields["source_ids"] = array(uuid());
            let metadata = properties(
                &[
                    "id",
                    "version",
                    "created_by",
                    "created_at",
                    "source_ids",
                    revision_name,
                ],
                revision_fields,
            );
            json!({"allOf":[metadata,schema(name)]})
        };
        let mut fields = json!({
            "id":uuid(), "created_at":{"type":"string","format":"date-time"}
        });
        let owner = match kind {
            "sources" => "contributor_id",
            "reviews" => "reviewer_id",
            "assets" => "uploaded_by",
            _ => "created_by",
        };
        if !versioned {
            fields[owner] = uuid();
        }
        let (request, output) = if versioned {
            revisions.push(revision.clone());
            let mut create_fields = json!({"content":schema(name),"status":schema("PublicationStatus"),"change_summary":nullable_string,"source_ids":array(uuid())});
            let mut required = vec!["content"];
            if kind == "papers" {
                create_fields["new_questions"] = array(schema("NewQuestion"));
            }
            fields["status"] = schema("PublicationStatus");
            fields["current_revision_id"] = uuid();
            fields["current_revision"] = revision.clone();
            fields["updated_at"] = json!({"type":"string","format":"date-time"});
            if kind == "solutions" {
                for field in ["question_revision_id", "question_node_id"] {
                    create_fields[field] = uuid();
                    fields[field] = uuid();
                    required.push(field);
                }
            }
            (
                properties(&required, create_fields),
                properties(
                    &["id", "status", "current_revision_id", "current_revision"],
                    fields,
                ),
            )
        } else {
            if kind == "assets" {
                let mut upload_fields = fields.clone();
                upload_fields["storage_key"] = uuid();
                fields["url"] = json!({"type":"string","format":"uri"});
                fields["access_level"] = schema("AccessLevel");
                (
                    json!({"oneOf":[schema("ExternalAssetInput"),{"allOf":[schema(name),
                        properties(&["upload_id","share_authorized"],json!({
                            "upload_id":uuid(),"share_authorized":{"type":"boolean"}
                        }))
                    ]}]}),
                    json!({"oneOf":[
                        {"allOf":[schema(name),properties(&["id",owner,"created_at","storage_key"],upload_fields)]},
                        properties(&["id",owner,"created_at","url","access_level"],fields)
                    ]}),
                )
            } else {
                (
                    schema(name),
                    json!({"allOf":[schema(name),properties(&["id",owner,"created_at"],fields)]}),
                )
            }
        };
        let mut page_fields = json!({
            "items":array(output.clone()),"next_offset":{"type":["integer","null"]}
        });
        let mut page_required = vec!["items"];
        if records::counted_list(kind) {
            page_fields["total_count"] = json!({
                "type":"integer","minimum":0,
                "description":"Number of visible records matching the filters, before pagination"
            });
            page_required.extend(["next_offset", "total_count"]);
        }
        let mut list = operation(
            &format!("List {kind}"),
            "200",
            "Page",
            properties(&page_required, page_fields),
            None,
            false,
        );
        list["parameters"] = json!(
            query
                .iter()
                .filter(|param| match param["name"].as_str() {
                    Some("owner_id") => !versioned,
                    Some("include_drafts" | "publication_statuses") => versioned,
                    Some(
                        "paper_kind" | "paper_kinds" | "include_history" | "year" | "term"
                        | "periods" | "course_id" | "course",
                    ) => kind == "papers",
                    _ => true,
                })
                .collect::<Vec<_>>()
        );
        let with_warnings = |value: Value| {
            if kind == "solutions" {
                json!({"allOf":[value,properties(&["warnings"],json!({
                    "warnings":array(schema("SolutionWarning"))
                }))]})
            } else {
                value
            }
        };
        let mut collection = json!({"get":list});
        if kind != "questions" {
            collection["post"] = operation(
                if kind == "papers" {
                    "Create a paper and import new questions"
                } else {
                    "Create record"
                },
                "201",
                "Created",
                with_warnings(output.clone()),
                Some(request),
                true,
            );
        }
        paths.insert(path, collection);
        paths.insert(
            detail_path.clone(),
            json!({"parameters":[path_id("id")],"get":operation(
                &format!("Read {kind} record"),"200","Record",output,None,false
            )}),
        );
        if versioned {
            let mut edit_fields = json!({"base_revision_id":uuid(),"content":schema(name),"change_summary":nullable_string});
            if kind != "questions" {
                edit_fields["source_ids"] = array(uuid());
            }
            paths.insert(format!("{detail_path}/revisions"), json!({
                "parameters":[path_id("id")],
                "get":operation("List revision history","200","History",properties(&["items"],json!({"items":array(revision.clone())})),None,false),
                "post":operation("Append a revision","200","New revision",with_warnings(revision.clone()),Some(properties(
                    &["base_revision_id","content"],edit_fields
                )),true)
            }));
            paths.insert(format!("{detail_path}/revisions/{{revision}}/restore"), json!({
                "parameters":[path_id("id"),path_id("revision")],
                "post":operation("Restore historical content as a new revision","200","New revision",with_warnings(revision),Some(properties(
                    &["base_revision_id"],json!({"base_revision_id":uuid(),"change_summary":nullable_string})
                )),true)
            }));
            paths.insert(format!("{detail_path}/status"), json!({
                "parameters":[path_id("id")],
                "put":operation("Change publication status","200","Updated record",object.clone(),Some(properties(
                    &["base_revision_id","status"],json!({"base_revision_id":uuid(),"status":schema("PublicationStatus")})
                )),true)
            }));
        }
    }
    let profile = properties(
        &["id", "username", "role", "status"],
        json!({
            "id":uuid(),"username":string,"display_name":nullable_string,
            "avatar_id":{"type":["string","null"],"format":"uuid"},"bio":nullable_string,
            "role":schema("Role"),"status":schema("UserStatus"),
            "created_at":{"type":"string","format":"date-time"},"updated_at":{"type":"string","format":"date-time"}
        }),
    );
    paths.insert("/api/v1/health".into(), json!({"get":operation("Check API liveness","200","Alive",json!({"type":"object","properties":{"status":{"const":"ok"}}}),None,false)}));
    paths.insert("/api/v1/openapi".into(), json!({"get":operation("Read the API contract","200","OpenAPI document",object.clone(),None,false)}));
    paths.insert("/api/v1/users/me".into(),json!({
        "get":operation("Read your account","200","Account",profile.clone(),None,true),
        "put":operation("Update your profile","200","Updated profile",profile.clone(),Some(schema("ProfileInput")),true)
    }));
    let institution = properties(
        &["id", "name", "created_at", "updated_at"],
        json!({
            "id":uuid(),"name":string,
            "created_at":{"type":"string","format":"date-time"},
            "updated_at":{"type":"string","format":"date-time"}
        }),
    );
    let catalog_parameters: Vec<_> = query
        .iter()
        .filter(|parameter| matches!(parameter["name"].as_str(), Some("q" | "offset" | "limit")))
        .cloned()
        .collect();
    let mut institution_list = operation(
        "List institutions",
        "200",
        "Page",
        properties(
            &["items", "next_offset"],
            json!({
                "items":array(institution.clone()),"next_offset":{"type":["integer","null"]}
            }),
        ),
        None,
        false,
    );
    institution_list["parameters"] = json!(catalog_parameters);
    paths.insert("/api/v1/institutions".into(),json!({
        "get":institution_list,
        "post":operation("Create an institution (admin)","201","Institution",institution.clone(),Some(schema("InstitutionInput")),true)
    }));
    paths.insert("/api/v1/institutions/{id}".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read an institution","200","Institution",institution.clone(),None,false),
        "put":operation("Update an institution (admin)","200","Institution",institution,Some(schema("InstitutionInput")),true)
    }));
    let department = properties(
        &["id", "name", "institution_id", "created_at", "updated_at"],
        json!({
            "id":uuid(),"name":string,"institution_id":uuid(),
            "created_at":{"type":"string","format":"date-time"},"updated_at":{"type":"string","format":"date-time"}
        }),
    );
    let mut department_list = operation(
        "List departments",
        "200",
        "Page",
        properties(
            &["items", "next_offset"],
            json!({"items":array(department.clone()),"next_offset":{"type":["integer","null"]}}),
        ),
        None,
        false,
    );
    let mut department_parameters = catalog_parameters.clone();
    department_parameters.push(json!({"in":"query","name":"institution_id","schema":uuid()}));
    department_list["parameters"] = json!(department_parameters);
    paths.insert("/api/v1/departments".into(),json!({
        "get":department_list,
        "post":operation("Create a department (admin)","201","Department",department.clone(),Some(schema("DepartmentInput")),true)
    }));
    paths.insert("/api/v1/departments/{id}".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read a department","200","Department",department.clone(),None,false),
        "put":operation("Update a department (admin)","200","Department",department,Some(schema("DepartmentInput")),true)
    }));
    let progress = schema("ProgressInput");
    paths.insert("/api/v1/papers/{id}/progress".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read my paper progress","200","Progress",progress.clone(),None,true),
        "put":operation("Set my viewed flag","200","Progress",progress.clone(),Some(progress.clone()),true)
    }));
    paths.insert(
        "/api/v1/papers/{id}/visit".into(),
        json!({"parameters":[path_id("id")],
            "post":operation("Mark this paper as viewed","200","Progress",progress,None,true)
        }),
    );
    let self_test_summary = properties(
        &["id", "name", "course_id", "created_at", "submitted_at"],
        json!({
            "id":uuid(),"name":{"type":"string"},"course_id":uuid(),
            "created_at":{"type":"string","format":"date-time"},
            "submitted_at":{"type":["string","null"],"format":"date-time"}
        }),
    );
    let self_test = json!({"allOf":[self_test_summary.clone(),properties(&["answers","marked_item_ids","grades"],json!({
        "answers":array(schema("ResponseAnswer")), "marked_item_ids":array(uuid()),
        "grades":array(schema("GradeResult"))
    }))]});
    let score_summary = properties(
        &["score_summary"],
        json!({
            "score_summary":{"anyOf":[schema("ScoreSummary"),{"type":"null"}]}
        }),
    );
    let self_test_detail = json!({"allOf":[self_test.clone(),score_summary.clone(),properties(&["body","items","questions"],json!({
        "body":{"type":"string"},
        "items":array(schema("SelfTestItem")),
        "questions":{"type":"object","additionalProperties":schema("QuestionNode")}
    }))]});
    let mut self_test_list = operation(
        "List my self-tests",
        "200",
        "Self-test page",
        properties(
            &["items", "next_offset", "total_count"],
            json!({
                "items":array(json!({"allOf":[self_test_summary,score_summary]})),
                "next_offset":{"type":["integer","null"]},
                "total_count":{"type":"integer","minimum":0}
            }),
        ),
        None,
        true,
    );
    let mut self_test_parameters = catalog_parameters.clone();
    self_test_parameters.extend(
        query
            .iter()
            .filter(|parameter| matches!(parameter["name"].as_str(), Some("course_id" | "periods")))
            .cloned(),
    );
    self_test_parameters.extend([
        json!({"in":"query","name":"institution_id","schema":uuid()}),
        json!({"in":"query","name":"department_id","schema":uuid()}),
        json!({"in":"query","name":"submitted","schema":{"type":"boolean"}}),
    ]);
    self_test_list["parameters"] = json!(self_test_parameters);
    paths.insert(
        "/api/v1/self-tests".into(),
        json!({
            "get": self_test_list,
            "post":operation("Create a private self-test","201","Self-test",
                self_test_detail.clone(),Some(schema("SelfTestInput")),true)
        }),
    );
    let mut delete = operation(
        "Permanently delete my self-test",
        "204",
        "Deleted",
        Value::Null,
        None,
        true,
    );
    delete["responses"]["204"] = json!({"description":"Deleted"});
    paths.insert("/api/v1/self-tests/{id}".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read my self-test","200","Self-test",self_test_detail.clone(),None,true),
        "delete":delete
    }));
    paths.insert(
        "/api/v1/self-tests/{id}/answers".into(),
        json!({"parameters":[path_id("id")],
            "put":operation("Replace or clear my self-test response","200","Saved response",
                schema("ResponseAnswer"),Some(schema("ResponseAnswer")),true)
        }),
    );
    paths.insert(
        "/api/v1/self-tests/{id}/marks".into(),
        json!({"parameters":[path_id("id")],
            "put":operation("Set or clear my self-test item mark","200","Saved mark",
                schema("SelfTestItemMark"),Some(schema("SelfTestItemMark")),true)
        }),
    );
    paths.insert("/api/v1/self-tests/{id}/submission".into(),json!({"parameters":[path_id("id")],
        "put":operation("Submit my self-test and grade objective answers","200","Submitted self-test",self_test,None,true)
    }));
    let grading = json!({"allOf":[self_test_detail,properties(&["solutions"],json!({
        "solutions":{"type":"object","additionalProperties":schema("SolutionContent")}
    }))]});
    paths.insert("/api/v1/self-tests/{id}/grading".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read grading context for my submitted self-test","200","Grading context",grading,None,true)
    }));
    paths.insert("/api/v1/self-tests/{id}/grades".into(),json!({"parameters":[path_id("id")],
        "put":operation("Grade a pending response","200","Saved grade",schema("GradeResult"),Some(schema("GradeInput")),true)
    }));

    let course = properties(
        &[
            "id",
            "name",
            "department_id",
            "department_name",
            "year",
            "term",
            "institution_id",
            "institution_name",
            "created_at",
            "updated_at",
        ],
        json!({
            "id":uuid(),"name":string,"department_id":uuid(),"department_name":string,
            "institution_id":uuid(),"institution_name":string,"code":nullable_string,
            "year":{"type":["integer","null"],"minimum":1000,"maximum":9999},
            "term":{"oneOf":[schema("CourseTerm"),{"type":"null"}]},
            "created_at":{"type":"string","format":"date-time"},
            "updated_at":{"type":"string","format":"date-time"}
        }),
    );
    let mut course_list = operation(
        "List courses",
        "200",
        "Page",
        properties(
            &["items", "next_offset"],
            json!({"items":array(course.clone()),"next_offset":{"type":["integer","null"]}}),
        ),
        None,
        false,
    );
    let mut course_parameters = catalog_parameters;
    course_parameters.extend(
        query
            .iter()
            .filter(|p| matches!(p["name"].as_str(), Some("year" | "term")))
            .cloned(),
    );
    course_parameters.push(json!({"in":"query","name":"institution_id","schema":uuid()}));
    course_parameters.push(json!({"in":"query","name":"department_id","schema":uuid()}));
    course_list["parameters"] = json!(course_parameters);
    paths.insert("/api/v1/courses".into(),json!({
        "get":course_list,
        "post":operation("Create a course","201","Course",course.clone(),Some(schema("CourseInput")),true)
    }));
    paths.insert("/api/v1/courses/{id}".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read a course","200","Course",course.clone(),None,false),
        "put":operation("Update a course (admin)","200","Course",course.clone(),Some(schema("CourseInput")),true)
    }));
    paths.insert(
        "/api/v1/users/me/followed-courses".into(),
        json!({
            "get":operation("List your followed courses","200","Followed courses",
                properties(&["items"],json!({"items":array(course)})),None,true)
        }),
    );
    let follow = properties(
        &["course_id", "followed"],
        json!({"course_id":uuid(),"followed":{"type":"boolean"}}),
    );
    paths.insert(
        "/api/v1/users/me/followed-courses/{course_id}".into(),
        json!({"parameters":[path_id("course_id")],
            "put":operation("Follow a course","200","Followed",follow.clone(),None,true),
            "delete":operation("Unfollow a course","200","Unfollowed",follow,None,true)
        }),
    );
    let mut tag_statistics = operation(
        "Read tag statistics",
        "200",
        "Statistics",
        properties(
            &[
                "question_count",
                "appearance_count",
                "paper_count",
                "sample_count",
                "exam_frequency",
            ],
            json!({
                "question_count":{"type":"integer"},"appearance_count":{"type":"integer"},
                "paper_count":{"type":"integer"},"sample_count":{"type":"integer","description":"Number of exam papers in the sample"},
                "exam_frequency":{"type":["number","null"]}
            }),
        ),
        None,
        false,
    );
    tag_statistics["parameters"] = json!(
        query
            .iter()
            .filter(|parameter| matches!(
                parameter["name"].as_str(),
                Some("course" | "course_id" | "year" | "term")
            ))
            .collect::<Vec<_>>()
    );
    paths.insert(
        "/api/v1/tags/{id}/statistics".into(),
        json!({
            "parameters":[path_id("id")],"get":tag_statistics
        }),
    );
    paths.insert(
        "/api/v1/users/{id}".into(),
        json!({"parameters":[path_id("id")],
        "get":operation("Read public profile","200","Public profile",profile.clone(),None,false)}),
    );
    paths.insert("/api/v1/users/by-username/{username}".into(),json!({
        "parameters":[{"in":"path","name":"username","required":true,"schema":string}],
        "get":operation("Read public profile by username","200","Public profile",profile.clone(),None,false)
    }));
    paths.insert("/api/v1/users/{id}/moderation".into(),json!({"parameters":[path_id("id")],
        "put":operation("Set account role and status (admin)","200","Updated profile",profile.clone(),Some(properties(
            &["role","status"],json!({"role":schema("Role"),"status":schema("UserStatus")})
        )),true)}));
    paths.insert("/api/v1/users/{id}/contributions".into(),json!({"parameters":[path_id("id"),
        {"in":"query","name":"timezone","description":"IANA time zone for public contribution dates","schema":{"type":"string","default":"UTC"}}],
        "get":operation("Read visible contributions","200","Contribution counts, records and public activity by date",properties(&["counts","objects","revisions","public_days"],json!({
            "counts":{"type":"object","additionalProperties":{"type":"integer"}},
            "objects":array(properties(&["id","kind"],json!({"id":uuid(),"kind":string}))),
            "revisions":array(properties(&["id","object_id","kind"],json!({"id":uuid(),"object_id":uuid(),"kind":string}))),
            "public_days":{"type":"object","description":"Counts of publicly visible revisions and sources by local date (YYYY-MM-DD)","additionalProperties":{"type":"integer"}}
        })),None,false)}));
    paths.insert("/api/v1/assets/upload".into(),json!({"post":operation("Authorize a direct Storage upload","200","Signed PUT URL",
        properties(&["upload_id","signed_url"],json!({"upload_id":uuid(),"signed_url":{"type":"string","format":"uri"}})),None,true)}));
    paths.insert("/api/v1/assets/{id}/file".into(),json!({
        "parameters":[path_id("id")],"get":{"summary":"Access an uploaded file or external link","parameters":[{"in":"query","name":"url","schema":{"type":"boolean"}}],"responses":{
            "200":{"description":"Resource URL as JSON when url=true (signed for uploads)","content":{"application/json":{"schema":properties(&["signed_url"],json!({"signed_url":{"type":"string","format":"uri"}}))}}},
            "307":{"description":"Resource URL (signed for uploads)","headers":{"Location":{"schema":{"type":"string","format":"uri"}}}},
            "404":{"description":"Asset not visible"},"502":{"description":"Storage request failed"}
        },"security":[{},{"supabase":[]}]}
    }));
    paths.insert("/api/v1/revisions/questions".into(), json!({
        "post": operation(
            "Read visible question contents by revision ID",
            "200", "Question contents keyed by revision ID; missing or inaccessible revisions are omitted",
            json!({"type":"object","additionalProperties":schema("QuestionNode")}),
            Some(json!({"type":"array","items":uuid(),"minItems":1,"maxItems":versions::QUESTION_BATCH_LIMIT})),
            false,
        )
    }));
    paths.insert("/api/v1/revisions/{id}".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read a pinned revision","200","Revision",json!({"oneOf":revisions}),None,false)}));
    paths.insert("/api/v1/revisions/{id}/context".into(),json!({"parameters":[path_id("id")],
        "get":operation("Read derived statistics, sources, and reviews","200","Revision context",properties(
            &["reviews","relations","verification_status"],json!({
                "statistics":schema("PaperStatistics"),"item_scores":{"type":"object","additionalProperties":{"type":["string","null"]}},
                "reviews":array(schema("ReviewInput")),
                "sources":array(json!({"allOf":[schema("SourceInput"),
                    properties(&["id","contributor_id","created_at"],json!({
                        "id":uuid(),"contributor_id":uuid(),"created_at":{"type":"string","format":"date-time"}
                    }))
                ]})),"relations":array(schema("RelationInput")),
                "verification_status":{"type":"object","additionalProperties":{"type":"object","additionalProperties":string}},
                "solutions":array(object.clone()),"appearances":array(schema("Appearance")),
                "tag_ids":array(uuid()),"tags":array(schema("TagInput")),"course_ids":array(uuid())
            })
        ),None,false)}));
    let context = paths["/api/v1/revisions/{id}/context"].clone();
    let mut assignment_context = context.clone();
    assignment_context["get"]["summary"] = json!("Read public assignment sources and reviews");
    paths.insert(
        "/api/v1/assignments/{id}/context".into(),
        assignment_context,
    );
    for kind in ["sources", "question-relations"] {
        paths.insert(format!("/api/v1/{kind}/{{id}}/context"), context.clone());
    }
    doc
}
