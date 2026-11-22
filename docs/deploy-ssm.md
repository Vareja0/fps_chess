# Deploy setup: GitHub Actions → EC2 over SSM

One-time AWS setup for the `deploy` job in `.github/workflows/docker.yml`.
Run with the AWS CLI as an admin. Fill these in first:

```sh
REGION=us-east-1
ACCOUNT=$(aws sts get-caller-identity --query Account --output text)
INSTANCE=i-0123456789abcdef0
```

## 1. The instance talks to SSM

The SSM agent ships with Amazon Linux 2/2023 and Ubuntu AMIs
(`sudo systemctl status amazon-ssm-agent`, or `snap.amazon-ssm-agent.amazon-ssm-agent` on Ubuntu).
Give the instance a role that lets the agent register:

```sh
aws iam create-role --role-name fps-chess-ec2 --assume-role-policy-document '{
  "Version": "2012-10-17",
  "Statement": [{"Effect": "Allow", "Principal": {"Service": "ec2.amazonaws.com"}, "Action": "sts:AssumeRole"}]
}'
aws iam attach-role-policy --role-name fps-chess-ec2 \
  --policy-arn arn:aws:iam::aws:policy/AmazonSSMManagedInstanceCore
aws iam create-instance-profile --instance-profile-name fps-chess-ec2
aws iam add-role-to-instance-profile --instance-profile-name fps-chess-ec2 --role-name fps-chess-ec2
aws ec2 associate-iam-instance-profile --region $REGION --instance-id $INSTANCE \
  --iam-instance-profile Name=fps-chess-ec2
```

(If the instance already has a profile, attach `AmazonSSMManagedInstanceCore` to its role instead.)
The instance needs outbound HTTPS. After a few minutes (or `sudo systemctl restart amazon-ssm-agent`):

```sh
aws ssm describe-instance-information --region $REGION \
  --query "InstanceInformationList[?InstanceId=='$INSTANCE'].PingStatus"   # ["Online"]
```

## 2. GitHub can assume a deploy role (OIDC)

Once per account:

```sh
aws iam create-open-id-connect-provider \
  --url https://token.actions.githubusercontent.com \
  --client-id-list sts.amazonaws.com
```

The role, trusted only by jobs in this repo's `fps-chess` environment:

```sh
aws iam create-role --role-name fps-chess-deploy --assume-role-policy-document "{
  \"Version\": \"2012-10-17\",
  \"Statement\": [{
    \"Effect\": \"Allow\",
    \"Principal\": {\"Federated\": \"arn:aws:iam::$ACCOUNT:oidc-provider/token.actions.githubusercontent.com\"},
    \"Action\": \"sts:AssumeRoleWithWebIdentity\",
    \"Condition\": {\"StringEquals\": {
      \"token.actions.githubusercontent.com:aud\": \"sts.amazonaws.com\",
      \"token.actions.githubusercontent.com:sub\": \"repo:Vareja0@163042408/fps_chess@1458271334:environment:fps-chess\"
    }}
  }]
}"

aws iam put-role-policy --role-name fps-chess-deploy --policy-name ssm-deploy --policy-document "{
  \"Version\": \"2012-10-17\",
  \"Statement\": [
    {\"Effect\": \"Allow\", \"Action\": \"ssm:SendCommand\", \"Resource\": [
      \"arn:aws:ec2:$REGION:$ACCOUNT:instance/$INSTANCE\",
      \"arn:aws:ssm:$REGION::document/AWS-RunShellScript\"
    ]},
    {\"Effect\": \"Allow\", \"Action\": \"ssm:GetCommandInvocation\", \"Resource\": \"*\"}
  ]
}"
```

The repo uses GitHub's immutable subject (`owner@id/repo@id`); check it with
`gh api repos/Vareja0/fps_chess/actions/oidc/customization/sub`. If `$ACCOUNT`
or `$REGION` is empty, the ARNs come out with `:::` and AWS refuses the role.

## 3. GitHub environment variables

```sh
gh variable set AWS_ROLE_ARN    --env fps-chess --body arn:aws:iam::$ACCOUNT:role/fps-chess-deploy
gh variable set AWS_REGION      --env fps-chess --body $REGION
gh variable set EC2_INSTANCE_ID --env fps-chess --body $INSTANCE
gh variable set EC2_APP_DIR     --env fps-chess --body /home/ec2-user/fps_chess   # compose file + .env
```

The SSH secrets (`EC2_HOST`, `EC2_USER`, `EC2_SSH_KEY`, `EC2_KNOWN_HOSTS`) are no
longer used; delete them and close port 22 in the security group if you don't
SSH in yourself.

## 4. On the host

- `EC2_APP_DIR` holds the stack's compose file (`docker-compose.yml`) and its
  `.env`. The deploy runs `docker compose pull` and `docker compose up -d --wait`
  there, with `APP_TAG=sha-<commit>` exported; it never writes these files.
- The app service names the pushed image, so a pull replaces it:
  `image: varejao/fps-chess:${APP_TAG:-latest}` (pins the deployed commit) or
  `image: varejao/fps-chess:latest`. A service with only `build: .` is never updated.
- Docker with the compose plugin (`docker compose version` ≥ 2.17, for `--wait-timeout`).
- The script runs as root: if the Docker Hub repo is private, `sudo docker login`.

## Try it without a push

```sh
aws ssm send-command --region $REGION --instance-ids $INSTANCE \
  --document-name AWS-RunShellScript --parameters 'commands=["docker ps"]' \
  --query Command.CommandId --output text
aws ssm get-command-invocation --region $REGION --instance-id $INSTANCE --command-id <id>
```

Then re-run the deploy: push to `production`, or `gh workflow run Docker --ref production`.
