package orcinus.network

import rego.v1

# FR-008: Production/env VPCs must segregate edge, app, data, and sandbox tiers,
# deny public ingress on data tier, and use SG-to-SG rules rather than wide CIDRs.

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_security_group"
    contains(rc.change.after.name, "data")
    ing := rc.change.after.ingress[_]
    cidr := ing.cidr_blocks[_]
    cidr == "0.0.0.0/0"
    msg := sprintf("data security group %s must not allow 0.0.0.0/0", [rc.address])
}

deny contains msg if {
    rc := input.resource_changes[_]
    rc.type == "aws_db_instance"
    rc.change.after.publicly_accessible == true
    msg := sprintf("RDS instance %s must not be publicly accessible", [rc.address])
}
